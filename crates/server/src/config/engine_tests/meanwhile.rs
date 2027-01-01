//! The roles that the clients changed while the file was being edited (F81,
//! F618): what the file changed applies to them as they are now.

use disvoice_protocol::ChannelAction;

use super::super::diff::diff;
use super::super::document::{ConfigDocument, RoleNames};
use super::super::patch::patch;
use super::super::rebase::{rebase, since};
use super::{FIXTURE, doc};

const RAID: &str = "# Ceux du raid.";
const MEMBER: &str = "# Les membres.";
const VISITOR: &str = "# Les visiteurs.";

/// A block of the file, without its comments.
fn block(id: &str, name: &str) -> String {
    format!(
        "[[roles]]\n{id}name = \"{name}\"\ncolor = \"gray\"\nparent = \"Tout le monde\"\nrights = []\n\n"
    )
}

/// The fixture without the role « Raid », nor what quotes it.
fn without_raid() -> String {
    let (start, end) = (FIXTURE.find(RAID).unwrap(), FIXTURE.find(MEMBER).unwrap());
    let text = format!("{}{}", &FIXTURE[..start], &FIXTURE[end..]);
    text.replace("[\"Raid\"]", "[]")
}

fn names(document: &ConfigDocument) -> Vec<&str> {
    let roles = document.roles().iter();
    roles.map(|role| role.name.as_str()).collect()
}

fn quoted(list: &RoleNames) -> Vec<&str> {
    list.as_slice().iter().map(|name| name.as_str()).collect()
}

/// What the state becomes once the file, `synced` until then, says `file`.
fn applied(synced: &str, file: &str, state: &str) -> ConfigDocument {
    let state = doc(state);
    let changes = since((&doc(synced), &doc(file)), &state).unwrap();
    rebase(&state, &changes).unwrap()
}

/// A client deleted « Raid », then gave its name to « Membre »: the file, which
/// still has both, is applied.
#[test]
fn the_name_of_a_role_deleted_by_a_client_is_taken_by_another() {
    let state = without_raid().replace("\"Membre\"", "\"Raid\"");
    let file = FIXTURE.replace("control = []", "control = [\"Membre\"]");
    let after = applied(FIXTURE, &file, &state);
    assert_eq!(
        names(&after),
        ["Admin", "Raid", "Visiteur", "Tout le monde"]
    );
    let control = after.defaults().allowed.get(ChannelAction::Control);
    assert_eq!(quoted(control), ["Raid"]);
}

/// The file renames a role that a client renamed too, whose old name another
/// one has now.
#[test]
fn a_role_renamed_on_both_sides_leaves_its_name() {
    let state = FIXTURE
        .replace("\"Membre\"", "\"Anciens\"")
        .replace("\"Raid\"", "\"Membre\"");
    let file = FIXTURE.replace("\"Membre\"", "\"Habitués\"");
    let after = applied(FIXTURE, &file, &state);
    let expected = ["Admin", "Membre", "Habitués", "Visiteur", "Tout le monde"];
    assert_eq!(names(&after), expected);
}

/// A role added at the end of the file, while a client deleted another: it stays
/// above the built-in ones.
#[test]
fn a_role_added_while_another_goes_is_at_its_place() {
    let file = FIXTURE.replace(VISITOR, &format!("{}{VISITOR}", block("", "Neuf")));
    let after = applied(FIXTURE, &file, &without_raid());
    let expected = ["Admin", "Membre", "Neuf", "Visiteur", "Tout le monde"];
    assert_eq!(names(&after), expected);
}

/// The file changed again before the identifier of a role that it created was
/// written there: the role is not created twice.
#[test]
fn a_role_without_identifier_yet_is_not_created_again() {
    let with = |id: &str| FIXTURE.replace(MEMBER, &format!("{}{MEMBER}", block(id, "Neuf")));
    let file = with("").replace("control = []", "control = [\"Neuf\"]");
    let after = applied(&with(""), &file, &with("id = 66\n"));
    assert_eq!(
        after,
        doc(&file.replace(&block("", "Neuf"), &block("id = 66\n", "Neuf")))
    );
}

/// Writing the identifier of a role touches none of the lists that quote it.
#[test]
fn an_identifier_is_written_without_a_change_of_the_lists() {
    let list = "control = [\n  \"Neuf\", # les derniers\n  \"Membre\",\n]";
    let with = |id: &str| {
        let text = FIXTURE.replace("control = []", list);
        text.replace(MEMBER, &format!("{}{MEMBER}", block(id, "Neuf")))
    };
    let mut toml: toml_edit::DocumentMut = with("").parse().unwrap();
    patch(&mut toml, &diff(&doc(&with("")), &doc(&with("id = 66\n")))).unwrap();
    let text = toml.to_string();
    assert!(text.contains(list), "{text}");
    assert!(text.contains("id = 66\n"), "{text}");
}
