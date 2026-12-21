//! Bounds of the texts of `text.rs`.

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
