//! F513: the format of the themes and the version of the protocol move
//! together. A client and a server that agree on the version must give the
//! same verdict on a theme, and a theme already made must keep applying: a
//! key added, removed or changed takes a new number of format and a new
//! version of the protocol. This crate is the only one that knows both.

use disvoice_protocol::{
    BackgroundDimensions, BackgroundSize, MAX_THEME_BACKGROUND_AREA, MAX_THEME_BACKGROUND_BYTES,
    MAX_THEME_BACKGROUND_PIXELS, PROTOCOL_VERSION, ThemeValues,
};
use disvoice_theme::{BuiltIn, FORMAT, format_outline};
use sha2::{Digest, Sha256};

/// A format, and the first version of the protocol that speaks it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Frozen {
    protocol: u32,
    format: u32,
    /// SHA-256 of `format_outline()`: its keys and their bounds.
    keys: &'static str,
}

/// Every format there has been. A line is added, none is ever edited: that
/// would hide the very change this test is here to show.
const FROZEN: [Frozen; 1] = [Frozen {
    protocol: 13,
    format: 1,
    keys: "4e1ca067e9e1c96916a529d43ae04707db1266fd6c3ef4ce7ce62783e6bf1257",
}];

/// What the code says today.
#[derive(Debug, Clone, Copy)]
struct Today<'a> {
    protocol: u32,
    format: u32,
    keys: &'a str,
}

/// Do the keys, the format and the protocol still go together? If not, what
/// to do.
fn check(frozen: &[Frozen], today: Today<'_>) -> Result<(), String> {
    let grows = |pair: &[Frozen]| {
        let [older, newer] = pair else { return false };
        older.protocol < newer.protocol && older.format < newer.format && older.keys != newer.keys
    };
    if !frozen.windows(2).all(grows) {
        return Err(
            "FROZEN: each line needs a format and a protocol above those of \
                    the line before it, and other keys"
                .to_owned(),
        );
    }
    let Some(last) = frozen.last() else {
        return Err("FROZEN is empty".to_owned());
    };
    let same = last.keys == today.keys && last.format == today.format;
    if same && last.protocol <= today.protocol {
        return Ok(());
    }
    let next = Today {
        protocol: today.protocol.max(last.protocol + 1),
        format: last.format + 1,
        ..today
    };
    Err(format!(
        "the format of the themes changed since format {} (protocol {}). A key or a \
         bound added, removed or changed needs all of this:\n\
         1. FORMAT = {} in crates/theme/src/schema.rs, with `since` and `takes` on a new \
         key, `removed_in` on a removed one;\n\
         2. PROTOCOL_VERSION = {} at least in crates/protocol/src/constants.rs, and \
         docs/PROTOCOL.md;\n\
         3. a line added to FROZEN, the others left as they are:\n   \
         Frozen {{ protocol: {}, format: {}, keys: \"{}\" }}",
        last.format,
        last.protocol,
        next.format,
        next.protocol,
        next.protocol,
        next.format,
        next.keys,
    ))
}

fn fingerprint(outline: &str) -> String {
    hex::encode(Sha256::digest(outline))
}

/// **The frozen test**: if it fails, its message says what to do.
#[test]
fn the_format_of_the_themes_is_tied_to_the_protocol() {
    let keys = fingerprint(&format_outline());
    let today = Today {
        protocol: PROTOCOL_VERSION,
        format: FORMAT,
        keys: &keys,
    };
    if let Err(what_to_do) = check(&FROZEN, today) {
        panic!("{what_to_do}");
    }
}

/// A key or a bound changed alone, or with only one of the two numbers, or
/// without a line added, does not pass.
#[test]
fn a_changed_key_needs_both_numbers() {
    let old = Frozen {
        protocol: 13,
        format: 1,
        keys: "old",
    };
    let line = |protocol, format| Frozen {
        protocol,
        format,
        keys: "new",
    };
    let today = |protocol, format, keys| Today {
        protocol,
        format,
        keys,
    };
    // A later protocol may leave the format alone.
    for protocol in [13, 14, 20] {
        assert_eq!(check(&[old], today(protocol, 1, "old")), Ok(()));
    }
    assert_eq!(check(&[old, line(15, 2)], today(15, 2, "new")), Ok(()));
    assert_eq!(check(&[old, line(15, 2)], today(16, 2, "new")), Ok(()));

    for (protocol, format) in [(13, 1), (13, 2), (14, 1), (14, 2)] {
        let missing = check(&[old], today(protocol, format, "new"));
        assert!(missing.is_err(), "no line added: {protocol}, {format}");
    }
    // A number moved for nothing.
    assert!(check(&[old], today(14, 2, "old")).is_err());
    assert!(check(&[old], today(12, 1, "old")).is_err());
    for (added, protocol, format) in [
        // The protocol, then the format, did not move.
        (line(13, 2), 13, 2),
        (line(14, 1), 14, 1),
        // They moved in the line, not in the code.
        (line(14, 2), 13, 2),
        (line(14, 2), 14, 1),
    ] {
        let refused = check(&[old, added], today(protocol, format, "new"));
        assert!(refused.is_err(), "{added:?}: {protocol}, {format}");
    }
    assert!(check(&[], today(13, 1, "old")).is_err());
}

#[test]
fn the_message_says_what_to_do() {
    let today = Today {
        protocol: 13,
        format: 1,
        keys: "cafe",
    };
    let message = check(&FROZEN, today).unwrap_err();
    for expected in [
        "FORMAT = 2 in crates/theme/src/schema.rs",
        "PROTOCOL_VERSION = 14 at least",
        "Frozen { protocol: 14, format: 2, keys: \"cafe\" }",
    ] {
        assert!(message.contains(expected), "{message}");
    }
}

/// The fingerprint sees a key, and a bound.
#[test]
fn a_bound_changes_the_fingerprint() {
    let outline = format_outline();
    let step = "backdrop.grid.step: 4..200\n";
    assert!(outline.contains(step), "{outline}");
    let wider = outline.replace(step, "backdrop.grid.step: 4..201\n");
    let shorter = outline.replace(step, "");
    let today = fingerprint(&outline);
    assert_ne!(fingerprint(&wider), today);
    assert_ne!(fingerprint(&shorter), today);
}

/// `crates/protocol` does not know `crates/theme`: here is what makes sure
/// that a theme one accepts can travel in the other.
#[test]
fn the_two_crates_have_the_same_bounds() {
    assert_eq!(
        disvoice_protocol::MAX_THEME_BYTES,
        disvoice_theme::MAX_THEME_BYTES
    );
    assert_eq!(
        MAX_THEME_BACKGROUND_BYTES,
        disvoice_theme::MAX_PREPARED_BYTES
    );
    assert_eq!(
        MAX_THEME_BACKGROUND_AREA,
        disvoice_theme::MAX_PREPARED_PIXELS
    );
    let side = u64::from(disvoice_theme::MAX_PREPARED_SIDE);
    assert_eq!(MAX_THEME_BACKGROUND_PIXELS, side);
    assert!(BackgroundSize::new(disvoice_theme::MAX_PREPARED_BYTES).is_ok());
    for built_in in BuiltIn::ALL {
        assert!(ThemeValues::new(built_in.source()).is_ok(), "{built_in:?}");
    }
    for (width, height) in [(1, 1), (32_000, 1_000), (1, 32_000_000), (5_656, 5_656)] {
        let (width, height) = disvoice_theme::prepared_size(width, height);
        let prepared = BackgroundDimensions::new(width.into(), height.into());
        assert!(prepared.is_ok(), "{width} x {height}");
    }
}

/// The same characters pass in both: no control character of ASCII or of
/// Latin-1 but for lines and tabs.
#[test]
fn the_two_crates_take_the_same_characters() {
    let built_in = BuiltIn::ALL[0].source();
    // The name of a built-in theme is refused to an import.
    let source = built_in.replacen("name = \"", "name = \"My ", 1);
    // The theme crate also refuses a carriage return without its line feed.
    for c in ('\0'..='\u{a0}').filter(|c| *c != '\r') {
        let text = format!("{source}\n# {c}\n");
        let travels = ThemeValues::new(text.as_str()).is_ok();
        let imports = disvoice_theme::Theme::parse(text.as_bytes()).is_ok();
        assert_eq!(imports, travels, "{c:?}");
        assert_eq!(imports, !c.is_control() || "\n\t".contains(c), "{c:?}");
    }
}
