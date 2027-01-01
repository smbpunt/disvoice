//! Direct messages (F315 to F326, F332 to F339, F378): the section of
//! the channels column, the right column of a conversation, its composer
//! and the buttons of a member's card, the blocked members and the
//! refusal of the "Profile" tab.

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
    /// Button of another member's card (F335, F378).
    Block,
    /// Button of a blocked member's card, of the composer of our direct
    /// message and of the list of my blocked members (F335, F336).
    Unblock,
    /// Title of the list of my blocked members, in the "Profile" tab
    /// (F335).
    BlockedTitle,
    /// That list, empty (not given by the specification).
    NoneBlocked,
    /// Box of the "Profile" tab (F339).
    RefuseDirect,
    /// In place of the composer of every conversation, for whoever does not
    /// see the members (F603).
    ReadOnly,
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
    /// In place of the composer of a direct message with a member I
    /// blocked (F336).
    YouBlocked(String),
    /// In place of the composer of a direct message whose other member is
    /// banned, and beside the greyed button of their card (F332, F378).
    CannotWrite(String),
    /// In place of the composer of a direct message whose other member
    /// refuses direct messages, and beside the greyed button of their card
    /// (F339).
    Refuses(String),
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
            (DirectLabel::Block, "Bloquer", "Block"),
            (DirectLabel::Unblock, "Débloquer", "Unblock"),
            (
                DirectLabel::BlockedTitle,
                "Membres bloqués",
                "Blocked members",
            ),
            (
                DirectLabel::NoneBlocked,
                "Aucun membre bloqué.",
                "No blocked members.",
            ),
            (
                DirectLabel::RefuseDirect,
                "Refuser les messages privés",
                "Refuse direct messages",
            ),
            (
                DirectLabel::ReadOnly,
                "Vous ne pouvez pas écrire en privé sur ce serveur.",
                "You cannot send direct messages on this server.",
            ),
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
            (
                DirectText::YouBlocked("bob".into()),
                "Vous avez bloqué bob.",
                "You blocked bob.",
            ),
            (
                DirectText::CannotWrite("bob".into()),
                "Vous ne pouvez plus écrire à bob.",
                "You can no longer write to bob.",
            ),
            (
                DirectText::Refuses("bob".into()),
                "bob n'accepte pas les messages privés.",
                "bob does not accept direct messages.",
            ),
        ];
        for (text, fr, en) in texts {
            assert_eq!(text.text(Lang::Fr), fr);
            assert_eq!(text.text(Lang::En), en);
        }
    }

    /// F336: a message and a file refused by `direct_unavailable` say the
    /// same words, without any other detail (the file's inside its sentence).
    #[test]
    fn a_refused_direct_message_or_file_says_mp_impossible() {
        use disvoice_protocol::ErrorCode;

        use crate::app::TimeZoneChoice;
        use crate::i18n::{ConnectionText, TransferWhy};
        let code = ErrorCode::DirectUnavailable;
        for (lang, words) in [
            (Lang::Fr, "MP impossible."),
            (Lang::En, "Direct message unavailable."),
        ] {
            let refusal = ConnectionText::Refusal(code.clone(), TimeZoneChoice::Fixed(0));
            assert_eq!(refusal.text(lang), words);
            // Inside a sentence of its own: without the final stop.
            let file = TransferWhy::Refused(code.clone()).text(lang);
            assert_eq!(file, words.trim_end_matches('.'));
        }
    }
}
