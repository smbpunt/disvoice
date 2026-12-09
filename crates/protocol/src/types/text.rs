//! Textes bornés, validés à la construction.

use std::fmt;
use std::marker::PhantomData;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::constants::{
    MAX_ICE_CANDIDATE_CHARS, MAX_MEDIA_ID_CHARS, MAX_MESSAGE_CHARS, MAX_NAME_CHARS,
    MAX_NICKNAME_CHARS, MAX_PASSWORD_CHARS, MAX_SDP_CHARS, MAX_SEARCH_CHARS, MIN_NICKNAME_CHARS,
};
use crate::error::ValidationError;

/// Sauts de ligne autorisés ou non.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lines {
    /// Une seule ligne.
    Single,
    /// Sauts de ligne et tabulations autorisés.
    Multi,
}

/// Espaces en début et en fin de texte.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edges {
    /// Interdits.
    Trimmed,
    /// Autorisés.
    Free,
}

/// Règle de validation d'un texte borné.
pub trait TextRule {
    /// Nom du champ, repris dans les erreurs.
    const FIELD: &'static str;
    /// Longueur minimale, en caractères.
    const MIN_CHARS: usize;
    /// Longueur maximale, en caractères.
    const MAX_CHARS: usize;
    /// Une ou plusieurs lignes.
    const LINES: Lines;
    /// Espaces en bord interdits ou non.
    const EDGES: Edges;
}

/// Texte dont la longueur et le contenu respectent la règle `R`.
/// En JSON : une chaîne.
pub struct BoundedText<R> {
    value: String,
    rule: PhantomData<fn() -> R>,
}

impl<R: TextRule> BoundedText<R> {
    /// Valide et construit le texte.
    pub fn new(value: impl Into<String>) -> Result<Self, ValidationError> {
        let value = value.into();
        validate::<R>(&value)?;
        Ok(Self {
            value,
            rule: PhantomData,
        })
    }

    /// Contenu du texte.
    pub fn as_str(&self) -> &str {
        &self.value
    }

    /// Rend la chaîne sous-jacente.
    pub fn into_inner(self) -> String {
        self.value
    }
}

fn validate<R: TextRule>(value: &str) -> Result<(), ValidationError> {
    let field = R::FIELD;
    let chars = value.chars().count();
    if chars < R::MIN_CHARS {
        return Err(ValidationError::TooShort {
            field,
            min: R::MIN_CHARS,
            actual: chars,
        });
    }
    if chars > R::MAX_CHARS {
        return Err(ValidationError::TooLong {
            field,
            max: R::MAX_CHARS,
            actual: chars,
        });
    }
    let allowed_control = |c: char| R::LINES == Lines::Multi && matches!(c, '\n' | '\r' | '\t');
    if value.chars().any(|c| c.is_control() && !allowed_control(c)) {
        return Err(ValidationError::ControlCharacter { field });
    }
    let blank_only = value.trim().is_empty() && !value.is_empty();
    if blank_only || (R::EDGES == Edges::Trimmed && value.trim() != value) {
        return Err(ValidationError::Untrimmed { field });
    }
    Ok(())
}

impl<R> Clone for BoundedText<R> {
    fn clone(&self) -> Self {
        Self {
            value: self.value.clone(),
            rule: PhantomData,
        }
    }
}

impl<R> PartialEq for BoundedText<R> {
    fn eq(&self, other: &Self) -> bool {
        self.value == other.value
    }
}

impl<R> Eq for BoundedText<R> {}

impl<R> fmt::Debug for BoundedText<R> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&self.value, f)
    }
}

impl<R> fmt::Display for BoundedText<R> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.value)
    }
}

impl<R> Serialize for BoundedText<R> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.value)
    }
}

impl<'de, R: TextRule> Deserialize<'de> for BoundedText<R> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(deserializer)?;
        Self::new(raw).map_err(serde::de::Error::custom)
    }
}

/// Règle des pseudos : 2 à 32 caractères, une ligne, sans espace en bord.
#[derive(Debug)]
pub enum NicknameRule {}
impl TextRule for NicknameRule {
    const FIELD: &'static str = "nickname";
    const MIN_CHARS: usize = MIN_NICKNAME_CHARS;
    const MAX_CHARS: usize = MAX_NICKNAME_CHARS;
    const LINES: Lines = Lines::Single;
    const EDGES: Edges = Edges::Trimmed;
}

/// Règle des messages de chat : 1 à 2000 caractères, texte brut multiligne (F30).
#[derive(Debug)]
pub enum MessageBodyRule {}
impl TextRule for MessageBodyRule {
    const FIELD: &'static str = "body";
    const MIN_CHARS: usize = 1;
    const MAX_CHARS: usize = MAX_MESSAGE_CHARS;
    const LINES: Lines = Lines::Multi;
    const EDGES: Edges = Edges::Free;
}

/// Règle des noms (serveur, catégorie, canal) : 1 à 64 caractères, une ligne.
#[derive(Debug)]
pub enum NameRule {}
impl TextRule for NameRule {
    const FIELD: &'static str = "name";
    const MIN_CHARS: usize = 1;
    const MAX_CHARS: usize = MAX_NAME_CHARS;
    const LINES: Lines = Lines::Single;
    const EDGES: Edges = Edges::Trimmed;
}

/// Règle du mot de passe serveur : 1 à 128 caractères, une ligne.
#[derive(Debug)]
pub enum PasswordRule {}
impl TextRule for PasswordRule {
    const FIELD: &'static str = "password";
    const MIN_CHARS: usize = 1;
    const MAX_CHARS: usize = MAX_PASSWORD_CHARS;
    const LINES: Lines = Lines::Single;
    const EDGES: Edges = Edges::Free;
}

/// Règle des descriptions de session SDP.
#[derive(Debug)]
pub enum SdpRule {}
impl TextRule for SdpRule {
    const FIELD: &'static str = "sdp";
    const MIN_CHARS: usize = 1;
    const MAX_CHARS: usize = MAX_SDP_CHARS;
    const LINES: Lines = Lines::Multi;
    const EDGES: Edges = Edges::Free;
}

/// Règle des lignes de candidat ICE.
#[derive(Debug)]
pub enum IceCandidateRule {}
impl TextRule for IceCandidateRule {
    const FIELD: &'static str = "candidate";
    const MIN_CHARS: usize = 1;
    const MAX_CHARS: usize = MAX_ICE_CANDIDATE_CHARS;
    const LINES: Lines = Lines::Single;
    const EDGES: Edges = Edges::Trimmed;
}

/// Règle des identifiants de média WebRTC (`mid`).
#[derive(Debug)]
pub enum MediaIdRule {}
impl TextRule for MediaIdRule {
    const FIELD: &'static str = "mid";
    const MIN_CHARS: usize = 1;
    const MAX_CHARS: usize = MAX_MEDIA_ID_CHARS;
    const LINES: Lines = Lines::Single;
    const EDGES: Edges = Edges::Trimmed;
}

/// Règle d'une recherche : 1 à 100 caractères, une ligne, pas uniquement
/// des blancs (F221).
#[derive(Debug)]
pub enum SearchQueryRule {}
impl TextRule for SearchQueryRule {
    const FIELD: &'static str = "query";
    const MIN_CHARS: usize = 1;
    const MAX_CHARS: usize = MAX_SEARCH_CHARS;
    const LINES: Lines = Lines::Single;
    const EDGES: Edges = Edges::Free;
}

/// Pseudo d'un utilisateur.
pub type Nickname = BoundedText<NicknameRule>;
/// Corps d'un message de chat.
pub type MessageBody = BoundedText<MessageBodyRule>;
/// Nom d'un serveur.
pub type ServerName = BoundedText<NameRule>;
/// Nom d'une catégorie.
pub type CategoryName = BoundedText<NameRule>;
/// Nom d'un canal.
pub type ChannelName = BoundedText<NameRule>;
/// Mot de passe serveur en clair (transmis uniquement sous TLS).
pub type ServerPassword = BoundedText<PasswordRule>;
/// Description de session SDP (offre ou réponse WebRTC).
pub type SessionDescription = BoundedText<SdpRule>;
/// Ligne de candidat ICE (`candidate:…`).
pub type IceCandidateLine = BoundedText<IceCandidateRule>;
/// Identifiant de média WebRTC (`mid`) d'une piste audio.
pub type MediaId = BoundedText<MediaIdRule>;
/// Texte d'une recherche dans les messages.
pub type SearchQuery = BoundedText<SearchQueryRule>;

/// Clé de comparaison d'un pseudo : deux pseudos de même clé sont considérés
/// identiques pour l'unicité (F04), sans tenir compte de la casse.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct NicknameKey(String);

impl NicknameKey {
    /// Contenu de la clé.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl BoundedText<NicknameRule> {
    /// Clé d'unicité du pseudo (insensible à la casse).
    pub fn key(&self) -> NicknameKey {
        NicknameKey(self.value.to_lowercase())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nickname_bounds() {
        assert!(Nickname::new("a").is_err());
        assert!(Nickname::new("ab").is_ok());
        assert!(Nickname::new("x".repeat(32)).is_ok());
        assert!(Nickname::new("x".repeat(33)).is_err());
        assert!(Nickname::new(" alice").is_err());
        assert!(Nickname::new("ali\nce").is_err());
        assert!(Nickname::new("Élodie").is_ok());
    }

    #[test]
    fn nickname_key_ignores_case() {
        let a = Nickname::new("Alice").unwrap();
        let b = Nickname::new("aLICE").unwrap();
        assert_eq!(a.key(), b.key());
    }

    #[test]
    fn message_body_counts_characters_not_bytes() {
        assert!(MessageBody::new("é".repeat(2000)).is_ok());
        assert!(MessageBody::new("é".repeat(2001)).is_err());
        assert!(MessageBody::new("").is_err());
        assert!(MessageBody::new("   ").is_err());
        assert!(MessageBody::new("ligne 1\nligne 2").is_ok());
        assert!(MessageBody::new("bip\u{7}").is_err());
    }

    #[test]
    fn search_query_bounds() {
        assert!(SearchQuery::new("é".repeat(100)).is_ok());
        assert!(SearchQuery::new("é".repeat(101)).is_err());
        assert!(SearchQuery::new("").is_err());
        assert!(SearchQuery::new("  ").is_err());
        assert!(SearchQuery::new("deux\nlignes").is_err());
        assert!(SearchQuery::new(" bord ").is_ok());
    }

    #[test]
    fn deserialization_validates() {
        assert!(serde_json::from_str::<ChannelName>("\"général\"").is_ok());
        assert!(serde_json::from_str::<ChannelName>("\"\"").is_err());
        let long = format!("\"{}\"", "x".repeat(65));
        assert!(serde_json::from_str::<ChannelName>(&long).is_err());
    }
}
