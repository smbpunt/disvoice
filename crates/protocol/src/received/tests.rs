//! The vocabulary follows the messages, and the log stays short.

use std::collections::BTreeSet;

use super::*;

/// Source of each enumeration of messages sent by a server.
const SOURCES: [(&str, &str); 12] = [
    ("ServerMessage", include_str!("../messages/server.rs")),
    ("ConfigEvent", include_str!("../messages/config_events.rs")),
    (
        "ProfileEvent",
        include_str!("../messages/profile_events.rs"),
    ),
    ("DirectEvent", include_str!("../messages/direct_events.rs")),
    (
        "LinkPreviewEvent",
        include_str!("../messages/link_preview.rs"),
    ),
    ("PriorityEvent", include_str!("../messages/priority.rs")),
    ("VideoEvent", include_str!("../messages/video.rs")),
    ("ThemeEvent", include_str!("../messages/theme.rs")),
    (
        "PlaybackEvent",
        include_str!("../messages/playback_events.rs"),
    ),
    ("MemberEvent", include_str!("../messages/members.rs")),
    ("RoleEvent", include_str!("../messages/roles.rs")),
    ("SettingsEvent", include_str!("../messages/settings.rs")),
];

/// Variants of this enumeration: the ones with a `type`, and how many pass
/// the reading on to another enumeration.
fn variants(name: &str, source: &str) -> (Vec<String>, usize) {
    let (_, body) = source.split_once(&format!("pub enum {name} {{\n")).unwrap();
    let (body, _) = body.split_once("\n}\n").unwrap();
    let (mut types, mut others, mut untagged) = (Vec::new(), 0, false);
    for line in body.lines() {
        let variant = line
            .strip_prefix("    ")
            .filter(|line| line.starts_with(|first: char| first.is_ascii_uppercase()));
        let Some(variant) = variant else {
            assert!(!line.contains("rename = "), "{name}: {line}");
            untagged |= line.trim() == "#[serde(untagged)]";
            continue;
        };
        let variant = variant.split(|c: char| !c.is_alphanumeric()).next();
        if std::mem::take(&mut untagged) {
            others += 1;
        } else {
            types.push(snake_case(variant.unwrap()));
        }
    }
    (types, others)
}

fn snake_case(name: &str) -> String {
    let mut snake = String::new();
    for letter in name.chars() {
        if letter.is_ascii_uppercase() && !snake.is_empty() {
            snake.push('_');
        }
        snake.push(letter.to_ascii_lowercase());
    }
    snake
}

/// A type missing from the list would be ignored instead of refused when it
/// is malformed.
#[test]
fn every_type_of_this_version_is_in_the_vocabulary() {
    let mut expected = BTreeSet::new();
    let mut others = 0;
    for (name, source) in SOURCES {
        let (types, passed_on) = variants(name, source);
        expected.extend(types);
        others += passed_on;
    }
    assert_eq!(others, SOURCES.len() - 1, "one source per enumeration");
    let listed = SERVER_MESSAGES.types.iter().map(|name| (*name).to_owned());
    assert_eq!(listed.collect::<BTreeSet<_>>(), expected);

    let (types, _) = variants("ToCompanion", include_str!("../companion/messages.rs"));
    assert_eq!(TO_COMPANION.types, types);
}

#[test]
fn every_subject_is_that_of_a_known_type() {
    for subject in SERVER_MESSAGES.subjects {
        let message_type = subject.message_type;
        assert!(
            SERVER_MESSAGES.types.contains(&message_type),
            "{message_type}"
        );
        assert!(!(subject.is_known)("from_the_future"), "{message_type}");
    }
}

/// F622: noted once per connection, cut, and never without end.
#[test]
fn something_unknown_is_noted_once() {
    let mut reader = MessageReader::default();
    let mut ignored = |message_type: &str| {
        let text = format!(r#"{{"type":"{message_type}"}}"#);
        assert_eq!(reader.read_server_message(&text).unwrap(), None);
        reader.noted.len()
    };
    assert_eq!(ignored("newer"), 1);
    assert_eq!(ignored("newer"), 1);
    assert_eq!(ignored(&"é".repeat(5_000)), 2);
    for rank in 0..200 {
        ignored(&format!("newer_{rank}"));
    }
    assert_eq!(reader.noted.len(), MAX_NOTED);
    assert!(
        reader
            .noted
            .iter()
            .all(|name| name.chars().count() <= MAX_NOTED_CHARS)
    );
}

/// The music program reads its server in the same way.
#[test]
fn the_music_program_ignores_what_it_does_not_know() {
    let mut reader = MessageReader::default();
    let unknown = r#"{"type":"from_the_future","stream":3}"#;
    assert_eq!(reader.read_to_companion(unknown).unwrap(), None);
    let close = r#"{"type":"close","stream":3,"added":1}"#;
    assert!(reader.read_to_companion(close).unwrap().is_some());
    assert!(reader.read_to_companion(r#"{"type":"close"}"#).is_err());
}
