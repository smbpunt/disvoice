//! Mentions à l'écran : `@pseudo` mis en évidence dans un message (F112),
//! message qui me mentionne surligné (F115), pseudos proposés sous la zone
//! d'écriture (F113). Qui est mentionné vient du serveur (`mentions` du
//! message) : on ne met en évidence que les pseudos qu'il a retenus.

use std::collections::HashMap;

use disvoice_protocol::{ChannelId, ChatMessage, EVERYONE_MENTION, MentionSet, UserId};

use super::super::composer::Proposed;
use super::super::intent::Intent;
use super::{SuggestionView, TextSegment};
use crate::state::ServerState;

/// Pseudos connus du client dans un canal : utilisateurs en ligne et
/// auteurs des messages chargés. Empruntés à l'état : aucune copie.
pub(super) fn known_nicknames(state: &ServerState, channel: ChannelId) -> HashMap<UserId, &str> {
    let mut known: HashMap<UserId, &str> = state
        .messages(channel)
        .into_iter()
        .map(|message| (message.author_id, message.author_nickname.as_str()))
        .collect();
    known.extend(
        state
            .users()
            .iter()
            .map(|user| (user.user_id, user.nickname.as_str())),
    );
    known
}

/// Texte d'un message découpé, les mentions retenues par le serveur à
/// part ; un mentionné dont le pseudo est inconnu du client reste du texte.
/// Avec `@tous`, le serveur ne donne pas la liste des mentionnés : seul
/// `@tous` est mis en évidence, un `@pseudo` voisin reste du texte faute
/// de savoir si le serveur l'a retenu.
pub(super) fn message_segments(
    message: &ChatMessage,
    known: &HashMap<UserId, &str>,
) -> Vec<TextSegment> {
    let names: Vec<&str> = match &message.mentions {
        MentionSet::Everyone => vec![EVERYONE_MENTION],
        MentionSet::Users { users } => users
            .as_slice()
            .iter()
            .filter_map(|user| known.get(user).copied())
            .collect(),
    };
    segments(message.body.as_str(), &names)
}

/// Découpe `body` : chaque `@nom` (en début de texte ou après un blanc,
/// sans tenir compte de la casse, suivi de la fin du texte ou d'un
/// caractère qui n'est ni lettre ni chiffre, le plus long nom l'emportant)
/// devient un morceau mis en évidence.
pub(super) fn segments(body: &str, names: &[&str]) -> Vec<TextSegment> {
    let mut out = Vec::new();
    let mut plain_from = 0;
    let mut cursor = 0;
    let mut previous: Option<char> = None;
    while let Some(character) = body[cursor..].chars().next() {
        let starts = character == '@' && previous.is_none_or(char::is_whitespace);
        let after = cursor + character.len_utf8();
        let matched = starts.then(|| longest(&body[after..], names)).flatten();
        if let Some(length) = matched {
            push(&mut out, &body[plain_from..cursor], false);
            push(&mut out, &body[cursor..after + length], true);
            cursor = after + length;
            plain_from = cursor;
            previous = body[..cursor].chars().next_back();
        } else {
            cursor = after;
            previous = Some(character);
        }
    }
    push(&mut out, &body[plain_from..], false);
    out
}

fn push(out: &mut Vec<TextSegment>, text: &str, mention: bool) {
    if !text.is_empty() {
        out.push(TextSegment {
            text: text.to_owned(),
            mention,
        });
    }
}

/// Longueur, en octets de `rest`, du plus long nom par lequel il commence.
fn longest(rest: &str, names: &[&str]) -> Option<usize> {
    names.iter().filter_map(|name| prefix_len(rest, name)).max()
}

/// `rest` commence-t-il par `name`, sans tenir compte de la casse, suivi
/// de la fin ou d'un caractère qui n'est ni lettre ni chiffre ? Rend la
/// longueur correspondante dans `rest`, en octets.
fn prefix_len(rest: &str, name: &str) -> Option<usize> {
    if name.is_empty() {
        return None;
    }
    let mut text = rest.char_indices();
    let mut end = 0;
    for wanted in name.chars() {
        let (index, character) = text.next()?;
        if !character.to_lowercase().eq(wanted.to_lowercase()) {
            return None;
        }
        end = index + character.len_utf8();
    }
    let bounded = rest[end..]
        .chars()
        .next()
        .is_none_or(|next| !next.is_alphanumeric());
    bounded.then_some(end)
}

/// Pseudos proposés sous la zone d'écriture, le choisi marqué (F113).
pub(super) fn suggestions(proposed: Option<Proposed<'_>>) -> Vec<SuggestionView> {
    let Some(proposed) = proposed else {
        return Vec::new();
    };
    proposed
        .names
        .iter()
        .enumerate()
        .map(|(index, name)| SuggestionView {
            label: format!("@{name}"),
            selected: index == proposed.selected,
            intent: Intent::PickSuggestion(index),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(segments: &[TextSegment]) -> Vec<(&str, bool)> {
        segments
            .iter()
            .map(|segment| (segment.text.as_str(), segment.mention))
            .collect()
    }

    /// F112 : les mentions retenues sont mises en évidence, le reste non.
    #[test]
    fn mentions_are_cut_out_of_the_text() {
        let names = ["Jean Pierre", "jean", "bob"];
        assert_eq!(
            shown(&segments("salut @jean pierre, et @Bob!", &names)),
            [
                ("salut ", false),
                ("@jean pierre", true),
                (", et ", false),
                ("@Bob", true),
                ("!", false)
            ]
        );
        // Ni au milieu d'un mot, ni suivi d'une lettre, ni pour un inconnu.
        assert_eq!(
            shown(&segments("moi@bob @bobby @carol", &names)),
            [("moi@bob @bobby @carol", false)]
        );
        assert_eq!(shown(&segments("@tous", &names)), [("@tous", false)]);
        assert_eq!(
            shown(&segments("@tous", &[EVERYONE_MENTION])),
            [("@tous", true)]
        );
        assert!(segments("", &names).is_empty());
    }

    /// F113 : la liste montre chaque pseudo et le choisi.
    #[test]
    fn suggestions_mark_the_selected_name() {
        let proposed = Proposed {
            names: vec!["bob", "Béa"],
            selected: 1,
        };
        let views = suggestions(Some(proposed));
        assert_eq!(views.len(), 2);
        assert_eq!(views[1].label, "@Béa");
        assert!(views[1].selected && !views[0].selected);
        assert_eq!(views[0].intent, Intent::PickSuggestion(0));
        assert!(suggestions(None).is_empty());
    }
}
