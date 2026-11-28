//! Contexte de conversation (F96) : les derniers messages du canal, dans
//! la limite de la taille réglée. Seuls les messages d'admins et du bot y
//! entrent : le type [`Speaker`] n'a pas d'autre cas. Logique pure.

use std::collections::VecDeque;

use disvoice_protocol::MessageId;

use crate::config::ContextLimits;
use crate::llm::{AssistantTurn, LlmMessage};

/// Auteur d'un message retenu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Speaker {
    /// Un admin, par son pseudo.
    Admin(String),
    /// Le bot lui-même.
    Bot,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Entry {
    id: MessageId,
    speaker: Speaker,
    text: String,
}

/// Messages retenus, du plus ancien au plus récent.
#[derive(Debug)]
pub struct Conversation {
    limits: ContextLimits,
    entries: VecDeque<Entry>,
}

impl Conversation {
    /// Conversation vide.
    pub fn new(limits: ContextLimits) -> Self {
        Self {
            limits,
            entries: VecDeque::new(),
        }
    }

    /// Retient un message d'un admin ou du bot ; les plus anciens au-delà
    /// de la limite sont oubliés.
    pub fn record(&mut self, id: MessageId, speaker: Speaker, text: &str) {
        self.entries.push_back(Entry {
            id,
            speaker,
            text: text.to_owned(),
        });
        while self.entries.len() > self.limits.messages() {
            self.entries.pop_front();
        }
    }

    /// Un message retenu a été modifié ; un message inconnu est ignoré.
    pub fn edited(&mut self, id: MessageId, text: &str) {
        if let Some(entry) = self.entries.iter_mut().find(|entry| entry.id == id) {
            entry.text = text.to_owned();
        }
    }

    /// Un message a été supprimé.
    pub fn deleted(&mut self, id: MessageId) {
        self.entries.retain(|entry| entry.id != id);
    }

    /// Contexte pour le LLM : les messages les plus récents qui tiennent
    /// dans la limite de caractères, du premier au dernier message d'admin
    /// (un fournisseur refuse une conversation qui finit par sa propre
    /// réponse), les messages consécutifs d'un même côté réunis.
    pub fn context(&self) -> Vec<LlmMessage> {
        let mut budget = self.limits.chars();
        let mut kept = Vec::new();
        for entry in self.entries.iter().rev() {
            let text = render(entry);
            let size = text.chars().count();
            if size > budget {
                break;
            }
            budget -= size;
            kept.push((entry.speaker.clone(), text));
        }
        kept.reverse();
        let is_admin = |(speaker, _): &(Speaker, String)| matches!(speaker, Speaker::Admin(_));
        let kept = match (
            kept.iter().position(is_admin),
            kept.iter().rposition(is_admin),
        ) {
            (Some(first), Some(last)) => &kept[first..=last],
            (None, _) | (_, None) => &kept[..0],
        };
        merge(kept)
    }
}

/// Texte d'un message tel que le LLM le voit : pseudo en tête pour un admin.
fn render(entry: &Entry) -> String {
    match &entry.speaker {
        Speaker::Admin(nickname) => format!("{nickname} : {}", entry.text),
        Speaker::Bot => entry.text.clone(),
    }
}

fn merge(kept: &[(Speaker, String)]) -> Vec<LlmMessage> {
    let mut messages: Vec<LlmMessage> = Vec::new();
    for (speaker, text) in kept {
        match (speaker, messages.last_mut()) {
            (Speaker::Admin(_), Some(LlmMessage::User(previous))) => {
                previous.push('\n');
                previous.push_str(text);
            }
            (Speaker::Bot, Some(LlmMessage::Assistant(previous))) => {
                previous.text.push('\n');
                previous.text.push_str(text);
            }
            (Speaker::Admin(_), _) => messages.push(LlmMessage::User(text.clone())),
            (Speaker::Bot, _) => messages.push(LlmMessage::Assistant(AssistantTurn {
                text: text.clone(),
                ..AssistantTurn::default()
            })),
        }
    }
    messages
}

#[cfg(test)]
mod tests {
    use disvoice_protocol::Id;

    use super::*;

    fn id(value: u64) -> MessageId {
        Id::new(value).unwrap()
    }

    fn admin(name: &str) -> Speaker {
        Speaker::Admin(name.to_owned())
    }

    fn bot_text(message: &LlmMessage) -> &str {
        match message {
            LlmMessage::Assistant(turn) => &turn.text,
            other => panic!("réponse du bot attendue : {other:?}"),
        }
    }

    #[test]
    fn admins_and_bot_alternate_with_merged_runs() {
        let mut conversation = Conversation::new(ContextLimits::new(10, 2_000).unwrap());
        conversation.record(id(1), Speaker::Bot, "Bonjour");
        conversation.record(id(2), admin("alice"), "crée #jeux");
        conversation.record(id(3), admin("bob"), "et #musique");
        conversation.record(id(4), Speaker::Bot, "C'est fait.");
        conversation.record(id(5), admin("alice"), "merci");
        conversation.record(id(6), Speaker::Bot, "De rien.");
        let context = conversation.context();
        assert_eq!(context.len(), 3, "ni début ni fin par le bot : {context:?}");
        assert_eq!(
            context[0],
            LlmMessage::User("alice : crée #jeux\nbob : et #musique".into())
        );
        assert_eq!(bot_text(&context[1]), "C'est fait.");
        assert_eq!(context[2], LlmMessage::User("alice : merci".into()));
    }

    #[test]
    fn context_is_bounded_by_messages_and_characters() {
        let mut conversation = Conversation::new(ContextLimits::new(3, 2_000).unwrap());
        for n in 1..=5 {
            conversation.record(id(n), admin("a"), &format!("m{n}"));
        }
        assert_eq!(
            conversation.context(),
            vec![LlmMessage::User("a : m3\na : m4\na : m5".into())]
        );

        let mut conversation = Conversation::new(ContextLimits::new(10, 2_000).unwrap());
        conversation.record(id(1), admin("a"), &"x".repeat(1_500));
        conversation.record(id(2), admin("a"), &"y".repeat(1_000));
        let context = conversation.context();
        assert_eq!(context.len(), 1);
        let LlmMessage::User(text) = &context[0] else {
            panic!("{context:?}");
        };
        assert!(text.starts_with("a : y"), "le plus ancien est oublié");
    }

    #[test]
    fn edits_and_deletions_follow_the_channel() {
        let mut conversation = Conversation::new(ContextLimits::new(10, 2_000).unwrap());
        conversation.record(id(1), admin("a"), "avant");
        conversation.record(id(2), Speaker::Bot, "…");
        conversation.edited(id(2), "réponse complète");
        conversation.edited(id(99), "inconnu");
        conversation.record(id(3), admin("a"), "après");
        assert_eq!(bot_text(&conversation.context()[1]), "réponse complète");
        conversation.deleted(id(1));
        conversation.deleted(id(3));
        assert!(conversation.context().is_empty(), "plus de message d'admin");
    }
}
