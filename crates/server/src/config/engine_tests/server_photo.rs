//! Picture of the server in the file (F366, F367): `server_photo` next to
//! the name, `true` when absent, read, rendered, compared, planned without
//! deletion, described and patched.

use disvoice_protocol::FeatureState;
use toml_edit::DocumentMut;

use super::super::diff::{Change, diff};
use super::super::patch::patch;
use super::super::plan::Plan;
use super::super::render::render;
use super::{Counts, FIXTURE, assert_fully_commented, doc};

/// The fixture with `server_photo = <value>` right after the name.
fn with_photo(value: &str) -> String {
    FIXTURE.replacen(
        "name = \"Mon serveur\"\n",
        &format!("name = \"Mon serveur\"\nserver_photo = {value}\n"),
        1,
    )
}

#[test]
fn the_server_photo_switch_is_read_and_rendered_next_to_the_name() {
    assert_eq!(doc(FIXTURE).settings().server_photo, FeatureState::Enabled);
    let on = doc(&with_photo("true"));
    assert_eq!(on.settings().server_photo, FeatureState::Enabled);
    let off = doc(&with_photo("false"));
    assert_eq!(off.settings().server_photo, FeatureState::Disabled);
    let rendered = render(&off);
    let name = rendered.find("name = \"Mon serveur\"").unwrap();
    let photo = rendered.find("server_photo = false").unwrap();
    let max_users = rendered.find("max_users = 50").unwrap();
    assert!(name < photo && photo < max_users, "{rendered}");
    assert_eq!(doc(&rendered), off);
    assert_fully_commented(&rendered);
    assert!(render(&on).contains("server_photo = true"));
    for refused in ["\"false\"", "0", "\"disabled\""] {
        let bad = with_photo(refused);
        assert!(super::super::parse::parse(&bad).is_err(), "{refused}");
    }
}

/// Disabling is a `modify` of the plan, never a deletion: the picture is
/// kept; the file is patched both ways.
#[test]
fn a_server_photo_change_is_planned_without_deletion_and_patched() {
    let (before, after) = (doc(FIXTURE), doc(&with_photo("false")));
    let changes = diff(&before, &after);
    let expected = Change::SetServerPhoto {
        from: FeatureState::Enabled,
        to: FeatureState::Disabled,
    };
    assert_eq!(changes, std::slice::from_ref(&expected));
    assert!(!expected.is_deletion());
    let plan = Plan::new(&before, &after, &Counts::default()).unwrap();
    assert!(!plan.has_deletions());
    assert_eq!(
        plan.lines(),
        ["désactive la photo du serveur (rien n'est effacé)"]
    );
    let mut toml: DocumentMut = FIXTURE.parse().unwrap();
    patch(&mut toml, &changes).unwrap();
    let patched = toml.to_string();
    assert_eq!(doc(&patched), after, "{patched}");
    assert!(patched.contains("# Mes notes sur ce serveur."), "{patched}");
    let back = diff(&after, &before);
    assert_eq!(
        Plan::new(&after, &before, &Counts::default())
            .unwrap()
            .lines(),
        ["active la photo du serveur"]
    );
    let mut toml: DocumentMut = patched.parse().unwrap();
    patch(&mut toml, &back).unwrap();
    let restored = toml.to_string();
    assert_eq!(doc(&restored), before);
    assert!(restored.contains("server_photo = true"), "{restored}");
}
