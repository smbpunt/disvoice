//! Emojis and reactions (F203 to F210): picker, pills, "who reacted"
//! tooltip and refusals. The text of the 5 emoji limit (F209) is the
//! one of the `reaction_limit_reached` refusal ([`super::ConnectionText`]).

use std::ops::Range;

use crate::app::EmojiCategory;

use super::{Lang, en, fr};

/// Text of the emojis and reactions, with its parameters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReactionText {
    /// "React" action of a message (F206).
    React,
    /// "Remove" action of a pill, for an admin (F210).
    Remove,
    /// Emoji button of the composer, as a tooltip (F203).
    EmojiButton,
    /// Prompt of the picker's search (F203).
    Search,
    /// Search without a result.
    NoResult,
    /// Tooltip whose answer has not arrived yet.
    Loading,
    /// "Who reacted" could not be loaded (F208).
    ReactorsFailed,
    /// Who reacted (F208): the nicknames, then the number of people not
    /// named.
    Reactors {
        /// Nicknames, 50 at most.
        names: Vec<String>,
        /// People beyond the nicknames given.
        others: u32,
    },
    /// Tab of a category of the picker, as a tooltip.
    Category(EmojiCategory),
    /// Reaction refused, with the reason.
    Failed(String),
}

impl ReactionText {
    /// Text in the asked language.
    pub fn text(&self, lang: Lang) -> String {
        match lang {
            Lang::Fr => fr::reactions::text(self),
            Lang::En => en::reactions::text(self),
        }
    }

    /// "Who reacted" (F208) and the bytes of each nickname in it, which
    /// opens its card (F308): the text of [`ReactionText::Reactors`].
    pub(crate) fn reactors(
        names: &[String],
        others: u32,
        lang: Lang,
    ) -> (String, Vec<Range<usize>>) {
        let (list, places) = joined(names);
        let text = match lang {
            Lang::Fr => fr::reactions::reactors(list, others),
            Lang::En => en::reactions::reactors(list, others),
        };
        (text, places)
    }
}

/// Nicknames joined by ", ", the start of "who reacted" in every
/// language, and the bytes of each.
pub(super) fn joined(names: &[String]) -> (String, Vec<Range<usize>>) {
    let mut list = String::new();
    let mut places = Vec::with_capacity(names.len());
    for name in names {
        if !list.is_empty() {
            list.push_str(", ");
        }
        let start = list.len();
        list.push_str(name);
        places.push(start..list.len());
    }
    (list, places)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reactors(others: u32, lang: Lang) -> String {
        let names = vec!["alice".to_owned(), "bob".to_owned()];
        ReactionText::Reactors { names, others }.text(lang)
    }

    /// F208: right singular and plural, in French and in English.
    #[test]
    fn others_are_counted_with_the_right_plural() {
        assert_eq!(reactors(0, Lang::Fr), "alice, bob");
        assert_eq!(reactors(1, Lang::Fr), "alice, bob et 1 autre");
        assert_eq!(reactors(2, Lang::Fr), "alice, bob et 2 autres");
        assert_eq!(reactors(1, Lang::En), "alice, bob and 1 other");
        assert_eq!(reactors(2, Lang::En), "alice, bob and 2 others");
    }

    /// F308: each nickname of "who reacted" is placed by the join itself,
    /// never searched in the text: a nickname that is also a word of the
    /// sentence keeps its own bytes.
    #[test]
    fn each_nickname_keeps_its_own_bytes() {
        let names = vec!["bob".to_owned(), "e".to_owned()];
        let (text, places) = ReactionText::reactors(&names, 1, Lang::Fr);
        assert_eq!(text, "bob, e et 1 autre");
        assert_eq!(places, [0..3, 5..6]);
        let (text, _) = ReactionText::reactors(&names, 2, Lang::En);
        assert_eq!(text, "bob, e and 2 others");
    }
}
