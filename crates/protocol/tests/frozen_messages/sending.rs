//! What the music program sends to a server older than itself. The server reads
//! it strictly: a word it does not know closes the connection and stops the
//! music, so the program sorts what it sends (docs/PROTOCOL.md, "Programme de
//! musique", "D'une version à l'autre").

use std::collections::{BTreeMap, BTreeSet};

use disvoice_protocol::companion::FromCompanion;
use disvoice_protocol::is_accepted_version;
use serde_json::Value;

use crate::json;
use crate::sets::{named, versions};

/// Fields whose text is free: another value is not another word.
const FREE: &[&str] = &[
    "public_key",
    "signature",
    "version",
    "title",
    "channel",
    "video_id",
    "yt_dlp",
];

/// Words that some accepted servers do not know, and that `Connection::send`
/// (`crates/music/src/link/connection.rs`) replaces or keeps for itself, each
/// with its test there: `("failed/reason/kind", "a_new_reason")`, or
/// `("type", "a_new_message")`.
const SORTED: &[(&str, &str)] = &[];

/// Words of some messages, by the place where they are written.
type Words = BTreeMap<String, BTreeSet<String>>;

fn words(messages: impl IntoIterator<Item = Value>) -> Words {
    let mut words = Words::new();
    for message in messages {
        let kind = message["type"].as_str().unwrap();
        for at in json::fields(&message) {
            let (object, key) = json::parent(&message, &at);
            let Some(word) = object[key].as_str().filter(|_| !FREE.contains(&key)) else {
                continue;
            };
            let place = match at.as_str() {
                "/type" => "type".to_owned(),
                at => format!("{kind}{}", json::general(at)),
            };
            words.entry(place).or_default().insert(word.to_owned());
        }
    }
    words
}

/// Words written now in a place where an accepted version had others, and that
/// no rule keeps from it. A new field has its own place: whoever does not know
/// it ignores it.
fn unsorted(now: &Words, frozen: &Words, sorted: &[(&str, &str)]) -> Vec<(String, String)> {
    let mut unsorted = Vec::new();
    for (place, known) in frozen {
        for word in now.get(place).into_iter().flatten() {
            if !known.contains(word) && !sorted.contains(&(place.as_str(), word.as_str())) {
                unsorted.push((place.clone(), word.clone()));
            }
        }
    }
    unsorted
}

/// F624, F626: a message or a value added to what the music program sends comes
/// with its rule for the servers that do not know it.
#[test]
fn a_word_added_to_the_music_program_is_sorted() {
    let messages = named::<FromCompanion>().into_iter();
    let now = words(messages.map(|(_, message)| serde_json::to_value(message).unwrap()));
    for version in versions() {
        let set = version.set::<FromCompanion>();
        if !is_accepted_version(set.protocol_version) {
            continue;
        }
        let unsorted = unsorted(&now, &words(set.messages.into_values()), SORTED);
        assert!(
            unsorted.is_empty(),
            "a server {} closes the connection on {unsorted:?}: Connection::send has to sort \
             them, then SORTED names them",
            version.name
        );
    }
}

#[test]
fn only_the_words_of_a_known_place_need_a_rule() {
    let message = |reason: &str| serde_json::json!({"type": "failed", "request_id": 1, "reason": {"kind": reason}});
    let frozen = words([message("live")]);
    let mut more = message("premiere");
    more["hint"] = "later".into();
    let now = words([
        message("live"),
        more,
        serde_json::json!({"type": "progress"}),
    ]);
    let reason = ("failed/reason/kind", "premiere");
    let owned = |(place, word): (&str, &str)| (place.to_owned(), word.to_owned());
    assert_eq!(
        unsorted(&now, &frozen, &[]),
        [owned(reason), owned(("type", "progress"))]
    );
    assert_eq!(
        unsorted(&now, &frozen, &[reason]),
        [owned(("type", "progress"))]
    );
}
