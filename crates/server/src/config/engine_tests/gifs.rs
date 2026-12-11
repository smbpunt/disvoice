//! The state of the GIF library in the file (F252): `gif_library` of
//! `[storage]`, enabled when absent, read, rendered, compared, described
//! and patched.

use disvoice_protocol::GifLibraryState;
use toml_edit::DocumentMut;

use super::super::describe::describe;
use super::super::diff::{Change, diff};
use super::super::patch::patch;
use super::super::render::render;
use super::{Counts, FIXTURE, assert_fully_commented, doc};

fn with_library(word: &str) -> String {
    format!("{FIXTURE}\n[storage]\ngif_library = \"{word}\"\n")
}

#[test]
fn the_library_state_is_read_and_rendered() {
    assert_eq!(
        doc(FIXTURE).settings().gif_library,
        GifLibraryState::Enabled
    );
    let disabled = doc(&with_library("disabled"));
    assert_eq!(disabled.settings().gif_library, GifLibraryState::Disabled);
    let rendered = render(&disabled);
    assert!(
        rendered.contains("gif_library = \"disabled\""),
        "{rendered}"
    );
    assert_eq!(doc(&rendered), disabled);
    assert_fully_commented(&rendered);
    let enabled = render(&doc(FIXTURE));
    assert!(enabled.contains("gif_library = \"enabled\""), "{enabled}");
    for refused in ["off", "Enabled", "true"] {
        let bad = with_library(refused);
        assert!(super::super::parse::parse(&bad).is_err(), "{refused}");
    }
}

#[test]
fn a_library_change_is_described_and_patched() {
    let (before, after) = (doc(FIXTURE), doc(&with_library("disabled")));
    let changes = diff(&before, &after);
    let expected = Change::SetGifLibrary {
        from: GifLibraryState::Enabled,
        to: GifLibraryState::Disabled,
    };
    assert_eq!(changes, std::slice::from_ref(&expected));
    let text = describe(&expected, &after, &Counts::default());
    assert_eq!(text, "désactive la banque de GIF");
    let mut toml: DocumentMut = FIXTURE.parse().unwrap();
    patch(&mut toml, &changes).unwrap();
    let patched = toml.to_string();
    assert_eq!(doc(&patched), after, "{patched}");
    assert_fully_commented(&patched);
    let back = diff(&after, &before);
    let mut toml: DocumentMut = patched.parse().unwrap();
    patch(&mut toml, &back).unwrap();
    assert_eq!(doc(&toml.to_string()), before);
}
