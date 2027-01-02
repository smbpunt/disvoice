//! Music and videos in the file (F541, F542, F545): `[playback]`, on and
//! without a music program when absent, and `playback` of a voice channel;
//! read, rendered, compared, planned without deletion, described and
//! patched.

use disvoice_protocol::{FeatureState, PublicKey};
use toml_edit::DocumentMut;

use super::super::diff::{Change, diff};
use super::super::parse::{Problem, parse};
use super::super::patch::patch;
use super::super::plan::Plan;
use super::super::render::render;
use super::{Counts, FIXTURE, assert_fully_commented, doc};
use crate::playback::settings::{CompanionKey, PlaybackSettings};

/// Public keys of the first two test vectors of RFC 8032.
const KEY: &str = "d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a";
const OTHER_KEY: &str = "3d4017c3e843895a92b70aa74d1b7ebc9c982ccf2ec4968cc0cd55f12af4660c";

fn with_playback(lines: &str) -> String {
    format!("{FIXTURE}\n[playback]\n{lines}\n")
}

fn with_key(key: &str) -> String {
    with_playback(&format!("companion_key = \"{key}\""))
}

fn key(hex: &str) -> Option<CompanionKey> {
    CompanionKey::new(PublicKey::from_hex(hex).unwrap()).ok()
}

/// The lines of the plan from one file to another, which deletes nothing.
fn planned(before: &str, after: &str) -> Vec<String> {
    let plan = Plan::new(&doc(before), &doc(after), &Counts::default()).unwrap();
    assert!(!plan.has_deletions());
    plan.lines().to_vec()
}

/// `before` brought to `after` by its changes, comments kept.
fn patched(before: &str, after: &str) -> String {
    let mut toml: DocumentMut = before.parse().unwrap();
    patch(&mut toml, &diff(&doc(before), &doc(after))).unwrap();
    let text = toml.to_string();
    assert_eq!(doc(&text), doc(after), "{text}");
    assert!(text.contains("# Mes notes sur ce serveur."), "{text}");
    text
}

#[test]
fn the_section_is_read_and_rendered() {
    let absent = doc(FIXTURE);
    assert_eq!(absent.settings().playback, PlaybackSettings::default());
    assert_eq!(doc(&with_playback("")), absent);
    let rendered = render(&absent);
    assert!(rendered.contains("[playback]\n"), "{rendered}");
    let set = |line: &str| line.starts_with("companion_key");
    assert!(!rendered.lines().any(set), "{rendered}");
    // How to declare a program is said even without one.
    assert!(rendered.contains("# de musique, facultatif et installé à part : companion_key"));

    let file = format!("enabled = false\ncompanion_key = \"{KEY}\"");
    let read = doc(&with_playback(&file));
    let expected = PlaybackSettings {
        state: FeatureState::Disabled,
        companion_key: key(KEY),
    };
    assert_eq!(read.settings().playback, expected);
    let rendered = render(&read);
    assert!(rendered.lines().any(set), "{rendered}");
    assert_eq!(doc(&rendered), read);
    assert_fully_commented(&rendered);
}

/// F545: a key that is not one is refused on its line, and says what is
/// expected; an unknown field and a switch between quotes are refused too.
#[test]
fn a_malformed_key_is_refused_with_its_line_and_its_reason() {
    let line = |text: &str| {
        let found = |line: &str| line.starts_with("companion_key");
        text.lines().position(found).unwrap() + 1
    };
    let refused = |text: &str| {
        let error = parse(text).unwrap_err();
        assert_eq!(error.location.line, line(text), "{error}");
        match error.problem {
            Problem::InvalidValue { field, reason } => {
                assert_eq!(field, "companion_key");
                reason
            }
            other => panic!("{other:?}"),
        }
    };
    let too_long = format!("{KEY}00");
    for malformed in ["", "secret", &KEY[..62], &too_long, &KEY.replace('d', "g")] {
        let reason = refused(&with_key(malformed));
        assert!(reason.contains("64 caractères hexadécimaux"), "{reason}");
    }
    let reason = refused(&with_playback("companion_key = 12"));
    assert!(reason.contains("64 caractères hexadécimaux"), "{reason}");
    // The right length, but no key: off the curve, then the neutral point.
    let off_curve = format!("02{}", "0".repeat(62));
    let neutral = format!("01{}", "0".repeat(62));
    for no_key in [&off_curve, &neutral] {
        let reason = refused(&with_key(no_key));
        assert!(reason.contains("Ed25519"), "{reason}");
        assert!(reason.contains("programme de musique"), "{reason}");
    }
    for text in ["enabled = \"false\"", "music = true"] {
        assert!(parse(&with_playback(text)).is_err(), "{text}");
    }
}

/// F542: the switch and the key are two changes, for one of them in the file
/// to leave the other as a client has just set it.
#[test]
fn the_switch_and_the_key_change_apart() {
    let off = with_playback("enabled = false");
    let changes = diff(&doc(FIXTURE), &doc(&off));
    let expected = Change::SetPlayback {
        from: FeatureState::Enabled,
        to: FeatureState::Disabled,
    };
    assert_eq!(changes, [expected]);
    let changes = diff(&doc(FIXTURE), &doc(&with_key(KEY)));
    let expected = Change::SetCompanionKey {
        from: None,
        to: key(KEY),
    };
    assert_eq!(changes, [expected]);
}

#[test]
fn the_plan_says_each_change_of_the_section() {
    let off = with_playback("enabled = false");
    let text =
        "désactive la musique et les vidéos sur tout le serveur (aucun réglage n'est effacé)";
    assert_eq!(planned(FIXTURE, &off), [text]);
    assert_eq!(planned(&off, FIXTURE), ["active la musique et les vidéos"]);
    let (first, second) = (with_key(KEY), with_key(OTHER_KEY));
    for (before, after, text) in [
        (
            FIXTURE,
            &*first,
            "déclare le programme de musique d75a…511a",
        ),
        (
            &first,
            &second,
            "change la clé du programme de musique : d75a…511a → 3d40…660c",
        ),
        (&second, FIXTURE, "retire le programme de musique 3d40…660c"),
    ] {
        assert_eq!(planned(before, after), [text]);
    }
}

#[test]
fn the_section_is_patched_both_ways() {
    let full = with_playback(&format!("enabled = false\ncompanion_key = \"{KEY}\""));
    let written = patched(FIXTURE, &full);
    assert_fully_commented(&written);
    let back = patched(&written, FIXTURE);
    assert!(back.contains("enabled = true"), "{back}");
    let line = |line: &str| line.starts_with("companion_key");
    assert!(!back.lines().any(line), "{back}");
    // An existing section keeps its own comments.
    let noted = with_playback(&format!("# Ma clé.\ncompanion_key = \"{KEY}\" # NAS"));
    let changed = patched(&noted, &with_key(OTHER_KEY));
    let expected = format!("# Ma clé.\ncompanion_key = \"{OTHER_KEY}\" # NAS");
    assert!(changed.contains(&expected), "{changed}");
}
