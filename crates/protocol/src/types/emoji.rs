//! Emoji d'une réaction (F205), validé contre la table Unicode de la crate
//! `emojis`, épinglée exactement : la table fait partie de la version 5 du
//! protocole.

use std::fmt;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::error::ValidationError;

/// Un emoji de la table, dans la forme exacte de la table (« pleinement
/// qualifiée », avec U+FE0F quand la table l'a), et rien d'autre. Chaque
/// teinte de peau est un emoji à part. Deux `Emoji` sont le même emoji
/// s'ils sont la même chaîne. En JSON : une chaîne (ex. `"👍"`).
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Emoji(&'static str);

impl Emoji {
    /// Valide et construit l'emoji : une autre écriture du même emoji (forme
    /// sans U+FE0F, par exemple), deux emojis ou une lettre sont refusés.
    pub fn new(text: &str) -> Result<Self, ValidationError> {
        match emojis::get(text) {
            Some(found) if found.as_str() == text => Ok(Self(found.as_str())),
            Some(_) | None => Err(ValidationError::NotAnEmoji { field: "emoji" }),
        }
    }

    /// L'emoji, tel qu'il s'écrit dans un message.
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
        // Forme pleinement qualifiée, avec U+FE0F.
        assert!(Emoji::new("\u{2764}\u{fe0f}").is_ok());
        // Chaque teinte de peau est un emoji à part.
        let toned = Emoji::new("👍🏽").unwrap();
        assert_ne!(toned, Emoji::new("👍").unwrap());
    }

    #[test]
    fn other_texts_are_refused() {
        // Lettre, chiffre, texte vide, deux emojis, emoji suivi d'un blanc.
        for text in ["a", "1", "", "👍👍", "👍 ", ":thumbsup:"] {
            assert!(Emoji::new(text).is_err(), "{text:?} accepté");
        }
        // Forme sans U+FE0F d'un emoji que la table écrit avec.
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
