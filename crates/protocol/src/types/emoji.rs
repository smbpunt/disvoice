//! Emoji of a reaction (F205), validated against the Unicode table of the
//! `emojis` crate, pinned exactly: the table is part of version 5 of the
//! protocol.

use std::fmt;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::error::ValidationError;

/// An emoji of the table, in the exact form of the table ("fully
/// qualified", with U+FE0F when the table has it), and nothing else. Each
/// skin tone is a separate emoji. Two `Emoji` are the same emoji if they
/// are the same string. In JSON: a string (e.g. `"👍"`).
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Emoji(&'static str);

impl Emoji {
    /// Validates and builds the emoji: another spelling of the same emoji
    /// (form without U+FE0F, for example), two emojis or a letter are
    /// rejected.
    pub fn new(text: &str) -> Result<Self, ValidationError> {
        match emojis::get(text) {
            Some(found) if found.as_str() == text => Ok(Self(found.as_str())),
            Some(_) | None => Err(ValidationError::NotAnEmoji { field: "emoji" }),
        }
    }

    /// The emoji, as written in a message.
    pub fn as_str(self) -> &'static str {
        self.0
    }
}

impl fmt::Debug for Emoji {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self.0, f)
    }
}

impl fmt::Display for Emoji {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0)
    }
}

impl Serialize for Emoji {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.0)
    }
}

impl<'de> Deserialize<'de> for Emoji {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(deserializer)?;
        Self::new(&raw).map_err(serde::de::Error::custom)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_forms_are_accepted() {
        assert_eq!(Emoji::new("👍").unwrap().as_str(), "👍");
        // Fully qualified form, with U+FE0F.
        assert!(Emoji::new("\u{2764}\u{fe0f}").is_ok());
        // Each skin tone is a separate emoji.
        let toned = Emoji::new("👍🏽").unwrap();
        assert_ne!(toned, Emoji::new("👍").unwrap());
    }

    #[test]
    fn other_texts_are_refused() {
        // Letter, number, empty text, two emojis, emoji followed by whitespace.
        for text in ["a", "1", "", "👍👍", "👍 ", ":thumbsup:"] {
            assert!(Emoji::new(text).is_err(), "{text:?} accepted");
        }
        // Form without U+FE0F of an emoji that the table writes with it.
        assert!(Emoji::new("\u{2764}").is_err());
    }

    #[test]
    fn json_is_validated() {
        assert_eq!(
            serde_json::to_string(&Emoji::new("🎉").unwrap()).unwrap(),
            "\"🎉\""
        );
        assert!(serde_json::from_str::<Emoji>("\"🎉\"").is_ok());
        assert!(serde_json::from_str::<Emoji>("\"x\"").is_err());
    }
}
