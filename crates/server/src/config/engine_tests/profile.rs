//! The parts of the profile in the file (F312): `[profile]`, each part
//! `true` when absent, read, rendered, compared, planned without deletion,
//! described and patched.

use disvoice_protocol::{FeatureState, ProfileFeatures};
use toml_edit::DocumentMut;

use super::super::diff::{Change, diff};
use super::super::patch::patch;
use super::super::plan::Plan;
use super::super::render::render;
use super::{Counts, FIXTURE, assert_fully_commented, doc};

fn with_profile(lines: &str) -> String {
    format!("{FIXTURE}\n[profile]\n{lines}\n")
}

fn disabled() -> ProfileFeatures {
    ProfileFeatures {
        photos: FeatureState::Disabled,
        links: FeatureState::Enabled,
        taglines: FeatureState::Disabled,
    }
}

#[test]
fn the_profile_parts_are_read_and_rendered() {
    assert_eq!(doc(FIXTURE).settings().profile, ProfileFeatures::default());
    let empty = doc(&with_profile(""));
    assert_eq!(empty.settings().profile, ProfileFeatures::default());
    let read = doc(&with_profile("photos = false\ntaglines = false"));
    assert_eq!(read.settings().profile, disabled());
    let rendered = render(&read);
    for line in ["photos = false", "links = true", "taglines = false"] {
        assert!(rendered.contains(line), "{line}: {rendered}");
    }
    assert_eq!(doc(&rendered), read);
    assert_fully_commented(&rendered);
    for refused in ["photos = \"false\"", "photos = 0", "avatars = true"] {
        let bad = with_profile(refused);
        assert!(super::super::parse::parse(&bad).is_err(), "{refused}");
    }
}

/// A part switched off is a `modify` of the plan, never a deletion: what
/// is stored is kept (P6).
#[test]
fn a_profile_change_is_planned_without_deletion_and_patched() {
    let (before, after) = (
        doc(FIXTURE),
        doc(&with_profile("photos = false\ntaglines = false")),
    );
    let changes = diff(&before, &after);
    let expected = Change::SetProfileFeatures {
        from: ProfileFeatures::default(),
        to: disabled(),
    };
    assert_eq!(changes, std::slice::from_ref(&expected));
    assert!(!expected.is_deletion());
    let plan = Plan::new(&before, &after, &Counts::default()).unwrap();
    assert!(!plan.has_deletions());
    assert_eq!(
        plan.lines(),
        ["profil : désactive les photos, désactive les accroches (rien n'est effacé)"]
    );
    let mut toml: DocumentMut = FIXTURE.parse().unwrap();
    patch(&mut toml, &changes).unwrap();
    let patched = toml.to_string();
    assert_eq!(doc(&patched), after, "{patched}");
    assert_fully_commented(&patched);
    let back = diff(&after, &before);
    let mut toml: DocumentMut = patched.parse().unwrap();
    patch(&mut toml, &back).unwrap();
    let restored = toml.to_string();
    assert_eq!(doc(&restored), before);
    assert!(restored.contains("photos = true"), "{restored}");
}
