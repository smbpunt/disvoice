//! Direct messages and groups in the file (F340, F367):
//! `[direct_messages]`, each switch `true` when absent, read, rendered,
//! compared, planned without deletion, described and patched.

use disvoice_protocol::FeatureState;
use toml_edit::DocumentMut;

use super::super::diff::{Change, diff};
use super::super::patch::patch;
use super::super::plan::Plan;
use super::super::render::render;
use super::{Counts, FIXTURE, assert_fully_commented, doc};
use crate::server_info::DirectFeatures;

fn with_direct(lines: &str) -> String {
    format!("{FIXTURE}\n[direct_messages]\n{lines}\n")
}

fn no_groups() -> DirectFeatures {
    DirectFeatures {
        messages: FeatureState::Enabled,
        groups: FeatureState::Disabled,
    }
}

#[test]
fn the_direct_switches_are_read_and_rendered() {
    assert_eq!(doc(FIXTURE).settings().direct, DirectFeatures::default());
    let empty = doc(&with_direct(""));
    assert_eq!(empty.settings().direct, DirectFeatures::default());
    let read = doc(&with_direct("groups = false"));
    assert_eq!(read.settings().direct, no_groups());
    let rendered = render(&read);
    for line in ["[direct_messages]", "enabled = true", "groups = false"] {
        assert!(rendered.contains(line), "{line}: {rendered}");
    }
    assert_eq!(doc(&rendered), read);
    assert_fully_commented(&rendered);
    // `keep` is refused until T126 adds the retention of direct messages,
    // which changes this case.
    for refused in ["enabled = \"false\"", "groups = 0", "keep = true"] {
        let bad = with_direct(refused);
        assert!(super::super::parse::parse(&bad).is_err(), "{refused}");
    }
}

/// A switch turned off is a `modify` of the plan, never a deletion: the
/// conversations are kept.
#[test]
fn a_direct_change_is_planned_without_deletion_and_patched() {
    let (before, after) = (doc(FIXTURE), doc(&with_direct("groups = false")));
    let changes = diff(&before, &after);
    let expected = Change::SetDirectFeatures {
        from: DirectFeatures::default(),
        to: no_groups(),
    };
    assert_eq!(changes, std::slice::from_ref(&expected));
    assert!(!expected.is_deletion());
    let plan = Plan::new(&before, &after, &Counts::default()).unwrap();
    assert!(!plan.has_deletions());
    assert_eq!(
        plan.lines(),
        ["messages privés : désactive les groupes (rien n'est effacé)"]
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
    assert!(restored.contains("groups = true"), "{restored}");
}
