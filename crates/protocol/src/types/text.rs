//! Bounded texts, validated at construction.

use std::fmt;
use std::marker::PhantomData;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::constants::{
    MAX_ICE_CANDIDATE_CHARS, MAX_MEDIA_ID_CHARS, MAX_MESSAGE_CHARS, MAX_NAME_CHARS,
    MAX_NICKNAME_CHARS, MAX_PASSWORD_CHARS, MAX_SDP_CHARS, MAX_SEARCH_CHARS, MIN_NICKNAME_CHARS,
};
use crate::error::ValidationError;

/// Whether line breaks are allowed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lines {
    /// A single line.
    Single,
    /// Line breaks and tabs allowed.
    Multi,
}

/// Whitespace at the start and end of the text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edges {
    /// Forbidden.
    Trimmed,
    /// Allowed.
    Free,
}

/// Characters allowed, beyond the line and edge rules.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Alphabet {
    /// Any character.
    Any,
    /// Only `A-Z a-z 0-9 _ -`: opaque identifiers and cursors.
    Opaque,
    /// Only `A-Z a-z 0-9 . _ -`, neither starting nor ending with `.`:
    /// handles of profile links.
    Handle,
    /// No line separator (U+2028, U+2029) nor bidirectional control
    /// (U+202A to U+202E, U+2066 to U+2069): one line of plain text
    /// (taglines).
    Plain,
    /// No path separator (`/`, `\`), no line separator (U+2028, U+2029)
    /// nor bidirectional control (U+202A to U+202E, U+2066 to U+2069), and
    /// neither `.` nor `..`: file names.
    FileName,
}

/// Validation rule of a bounded text.
pub trait TextRule {
    /// Name of the field, repeated in errors.
    const FIELD: &'static str;
    /// Minimum length, in characters.
    const MIN_CHARS: usize;
    /// Maximum length, in characters.
    const MAX_CHARS: usize;
    /// One or several lines.
    const LINES: Lines;
    /// Whether edge whitespace is forbidden.
    const EDGES: Edges;
    /// Characters allowed; any by default.
    const ALPHABET: Alphabet = Alphabet::Any;
}

/// Text whose length and content comply with the rule `R`.
/// In JSON: a string.
pub struct BoundedText<R> {
    value: String,
    rule: PhantomData<fn() -> R>,
}

impl<R: TextRule> BoundedText<R> {
    /// Validates and builds the text.
    pub fn new(value: impl Into<String>) -> Result<Self, ValidationError> {
        let value = value.into();
        validate::<R>(&value)?;
        Ok(Self {
            value,
            rule: PhantomData,
        })
    }

    /// Content of the text.
    pub fn as_str(&self) -> &str {
        &self.value
    }

    /// Returns the underlying string.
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
    check_alphabet(R::ALPHABET, field, value)
}

fn check_alphabet(
    alphabet: Alphabet,
    field: &'static str,
    value: &str,
) -> Result<(), ValidationError> {
    match alphabet {
        Alphabet::Any => Ok(()),
        Alphabet::Opaque => {
            let allowed = |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '-');
            if value.chars().all(allowed) {
                Ok(())
            } else {
                Err(ValidationError::ForbiddenCharacter { field })
            }
        }
        Alphabet::Handle => {
            let allowed = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-');
            let dotted_edge = value.starts_with('.') || value.ends_with('.');
            if value.chars().all(allowed) && !dotted_edge {
                Ok(())
            } else {
                Err(ValidationError::ForbiddenCharacter { field })
            }
        }
        Alphabet::Plain => {
            if value.chars().any(misleading) {
                Err(ValidationError::ForbiddenCharacter { field })
            } else {
                Ok(())
            }
        }
        Alphabet::FileName => {
            if value.contains(['/', '\\']) || value.chars().any(misleading) {
                Err(ValidationError::ForbiddenCharacter { field })
            } else if matches!(value, "." | "..") {
                Err(ValidationError::ReservedName { field })
            } else {
                Ok(())
            }
        }
    }
}

/// Line and paragraph separators (U+2028, U+2029) and bidirectional
/// controls (U+202A to U+202E, U+2066 to U+2069): they break a line, or
/// make a text look like another one (`exe.txt` shown for `txt.exe`).
fn misleading(c: char) -> bool {
    matches!(c, '\u{2028}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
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

/// Rule for nicknames: 2 to 32 characters, one line, no edge whitespace.
#[derive(Debug)]
pub enum NicknameRule {}
impl TextRule for NicknameRule {
    const FIELD: &'static str = "nickname";
    const MIN_CHARS: usize = MIN_NICKNAME_CHARS;
    const MAX_CHARS: usize = MAX_NICKNAME_CHARS;
    const LINES: Lines = Lines::Single;
    const EDGES: Edges = Edges::Trimmed;
}

/// Rule for chat messages: 1 to 2000 characters, multiline plain text (F30).
#[derive(Debug)]
pub enum MessageBodyRule {}
impl TextRule for MessageBodyRule {
    const FIELD: &'static str = "body";
    const MIN_CHARS: usize = 1;
    const MAX_CHARS: usize = MAX_MESSAGE_CHARS;
    const LINES: Lines = Lines::Multi;
    const EDGES: Edges = Edges::Free;
}

/// Rule for names (server, category, channel): 1 to 64 characters, one line.
#[derive(Debug)]
pub enum NameRule {}
impl TextRule for NameRule {
    const FIELD: &'static str = "name";
    const MIN_CHARS: usize = 1;
    const MAX_CHARS: usize = MAX_NAME_CHARS;
    const LINES: Lines = Lines::Single;
    const EDGES: Edges = Edges::Trimmed;
}

/// Rule for the server password: 1 to 128 characters, one line.
#[derive(Debug)]
pub enum PasswordRule {}
impl TextRule for PasswordRule {
    const FIELD: &'static str = "password";
    const MIN_CHARS: usize = 1;
    const MAX_CHARS: usize = MAX_PASSWORD_CHARS;
    const LINES: Lines = Lines::Single;
    const EDGES: Edges = Edges::Free;
}

/// Rule for SDP session descriptions.
#[derive(Debug)]
pub enum SdpRule {}
impl TextRule for SdpRule {
    const FIELD: &'static str = "sdp";
    const MIN_CHARS: usize = 1;
    const MAX_CHARS: usize = MAX_SDP_CHARS;
    const LINES: Lines = Lines::Multi;
    const EDGES: Edges = Edges::Free;
}

/// Rule for ICE candidate lines.
#[derive(Debug)]
pub enum IceCandidateRule {}
impl TextRule for IceCandidateRule {
    const FIELD: &'static str = "candidate";
    const MIN_CHARS: usize = 1;
    const MAX_CHARS: usize = MAX_ICE_CANDIDATE_CHARS;
    const LINES: Lines = Lines::Single;
    const EDGES: Edges = Edges::Trimmed;
}

/// Rule for WebRTC media identifiers (`mid`).
#[derive(Debug)]
pub enum MediaIdRule {}
impl TextRule for MediaIdRule {
    const FIELD: &'static str = "mid";
    const MIN_CHARS: usize = 1;
    const MAX_CHARS: usize = MAX_MEDIA_ID_CHARS;
    const LINES: Lines = Lines::Single;
    const EDGES: Edges = Edges::Trimmed;
}

/// Rule for a search: 1 to 100 characters, one line, not whitespace-only
/// (F221).
#[derive(Debug)]
pub enum SearchQueryRule {}
impl TextRule for SearchQueryRule {
    const FIELD: &'static str = "query";
    const MIN_CHARS: usize = 1;
    const MAX_CHARS: usize = MAX_SEARCH_CHARS;
    const LINES: Lines = Lines::Single;
    const EDGES: Edges = Edges::Free;
}

/// Nickname of a user.
pub type Nickname = BoundedText<NicknameRule>;
/// Body of a chat message.
pub type MessageBody = BoundedText<MessageBodyRule>;
/// Name of a server.
pub type ServerName = BoundedText<NameRule>;
/// Name of a category.
pub type CategoryName = BoundedText<NameRule>;
/// Name of a channel.
pub type ChannelName = BoundedText<NameRule>;
/// Server password in clear (transmitted over TLS only).
pub type ServerPassword = BoundedText<PasswordRule>;
/// SDP session description (WebRTC offer or answer).
pub type SessionDescription = BoundedText<SdpRule>;
/// ICE candidate line (`candidate:…`).
pub type IceCandidateLine = BoundedText<IceCandidateRule>;
/// WebRTC media identifier (`mid`) of an audio track.
pub type MediaId = BoundedText<MediaIdRule>;
/// Text of a search in messages.
pub type SearchQuery = BoundedText<SearchQueryRule>;

/// Comparison key of a nickname: two nicknames with the same key are
/// considered identical for uniqueness (F04), ignoring case.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct NicknameKey(String);

impl NicknameKey {
    /// Content of the key.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl BoundedText<NicknameRule> {
    /// Uniqueness key of the nickname (case-insensitive).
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
