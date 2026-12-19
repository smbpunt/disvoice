//! Emojis and reactions, in English.

use crate::app::EmojiCategory;
use crate::i18n::reactions::{ReactionText, joined};

pub(crate) fn text(text: &ReactionText) -> String {
    match text {
        ReactionText::React => "React".to_owned(),
        ReactionText::Remove => "Remove".to_owned(),
        ReactionText::EmojiButton => "Emoji".to_owned(),
        ReactionText::Search => "Search emoji".to_owned(),
        ReactionText::NoResult => "No emoji found".to_owned(),
        ReactionText::Loading => "Loading…".to_owned(),
        ReactionText::ReactorsFailed => "List unavailable".to_owned(),
        ReactionText::Reactors { names, others } => reactors(joined(names).0, *others),
        ReactionText::Category(category) => category_name(*category).to_owned(),
        ReactionText::Failed(reason) => format!("Reaction refused: {reason}"),
    }
}

/// "alice, bob and 1 other": the list, then the people not named.
pub(crate) fn reactors(list: String, others: u32) -> String {
    match others {
        0 => list,
        1 => format!("{list} and 1 other"),
        many => format!("{list} and {many} others"),
    }
}

fn category_name(category: EmojiCategory) -> &'static str {
    match category {
        EmojiCategory::Smileys => "Smileys & Emotion",
        EmojiCategory::People => "People & Body",
        EmojiCategory::Animals => "Animals & Nature",
        EmojiCategory::Food => "Food & Drink",
        EmojiCategory::Travel => "Travel & Places",
        EmojiCategory::Activities => "Activities",
        EmojiCategory::Objects => "Objects",
        EmojiCategory::Symbols => "Symbols",
        EmojiCategory::Flags => "Flags",
    }
}
