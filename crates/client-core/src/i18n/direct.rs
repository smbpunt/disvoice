//! Direct messages (F315 to F326, F378): the section of the channels
//! column, the right column of a conversation, its composer and the
//! button of a member's card.

use super::{Lang, en, fr};

/// Label of the direct messages, without a parameter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DirectLabel {
    /// Title of the section under the channels (F323).
    Section,
    /// The section without any conversation (F323).
    Empty,
    /// The next page of the list (F323).
    More,
    /// Hides a conversation from my list (F325).
    Hide,
    /// Button of another member's card (F378).
    SendDirect,
    /// Before the excerpt of my own last message (F323).
    YouPrefix,
}

impl DirectLabel {
    /// Text in the requested language.
    pub fn text(self, lang: Lang) -> &'static str {
        match lang {
            Lang::Fr => fr::direct::label(self),
            Lang::En => en::direct::label(self),
        }
    }
}

/// Sentence of the direct messages, with its parameters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DirectText {
    /// Title of the right column of a conversation: its participants.
    Participants(usize),
    /// Placeholder of the composer of a conversation, with the nickname
    /// of the other member.
    WritePlaceholder(String),
    /// Place of a conversation in "Talking about you": server, then the
    /// conversation (F324).
    Place(String, String),
}

impl DirectText {
    /// Text in the requested language.
    pub fn text(&self, lang: Lang) -> String {
        match lang {
            Lang::Fr => fr::direct::text(self),
            Lang::En => en::direct::text(self),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// F323, F325, F378: the words of the specification in French, and an
    /// English text for each.
    #[test]
    fn the_direct_labels_are_translated() {
        let labels = [
            (DirectLabel::Section, "Messages privés", "Direct messages"),
            (
                DirectLabel::Empty,
                "Aucun message privé.",
                "No direct messages.",
            ),
            (DirectLabel::More, "Voir plus", "See more"),
            (DirectLabel::Hide, "Masquer", "Hide"),
            (
                DirectLabel::SendDirect,
                "Envoyer un message privé",
                "Send a direct message",
            ),
            (DirectLabel::YouPrefix, "Vous : ", "You: "),
        ];
        for (label, fr, en) in labels {
            assert_eq!(label.text(Lang::Fr), fr);
            assert_eq!(label.text(Lang::En), en);
        }
    }

    /// F323, F324: the sentences in both languages.
    #[test]
    fn the_direct_sentences_are_translated() {
        let texts = [
            (
                DirectText::Participants(2),
                "Participants · 2",
                "Participants · 2",
            ),
            (
                DirectText::WritePlaceholder("bob".into()),
                "Écrire à bob",
                "Message bob",
            ),
            (
                DirectText::Place("Chez nous".into(), "bob".into()),
                "Chez nous · bob",
                "Chez nous · bob",
            ),
        ];
        for (text, fr, en) in texts {
            assert_eq!(text.text(Lang::Fr), fr);
            assert_eq!(text.text(Lang::En), en);
        }
    }
}
