//! Lists of `[defaults]` added to a file (F627): they quote the roles as this
//! file names them, and never open anything to another one.

use super::complete::completed;
use super::{FIXTURE, doc};

/// The reference file without its list of who writes.
fn without_write() -> String {
    let line = "# Qui écrit.\nwrite = [\"Membre\"]\n";
    assert!(FIXTURE.contains(line));
    FIXTURE.replacen(line, "", 1)
}

/// The database, where this is who writes.
fn state(write: &str) -> String {
    FIXTURE.replacen("write = [\"Membre\"]", &format!("write = {write}"), 1)
}

/// The line added to `text`.
fn write_line(text: &str, state: &str) -> String {
    let (after, added) = completed(text, &doc(state));
    assert!(added.contains(&"defaults.write".to_owned()));
    let mut lines = after.lines().filter(|line| line.starts_with("write = "));
    let line = lines.next().unwrap().to_owned();
    assert_eq!(lines.next(), None);
    line
}

/// A role renamed in the file, or by a client, is quoted by the name that the
/// file gives it.
#[test]
fn a_renamed_role_is_quoted_by_its_name_in_the_file() {
    let file = without_write().replace("\"Membre\"", "\"Habitué\"");
    let state = state("[\"Membre\", \"Raid\"]");
    assert_eq!(write_line(&file, &state), "write = [\"Habitué\", \"Raid\"]");
}

/// Two roles that exchange their names stay the same roles.
#[test]
fn roles_that_exchange_their_names_are_not_mixed_up() {
    let swap = |text: &str| {
        let text = text.replace("\"Membre\"", "\"?\"");
        text.replace("\"Raid\"", "\"Membre\"")
            .replace("\"?\"", "\"Raid\"")
    };
    let line = write_line(&swap(&without_write()), &state("[\"Membre\"]"));
    assert_eq!(line, "write = [\"Raid\"]");
}

/// A role that the file does not have is not quoted, even if another one has
/// taken its name: the list closes, it does not open.
#[test]
fn a_role_gone_from_the_file_opens_nothing_to_another() {
    let start = without_write().find("# Ceux du raid.").unwrap();
    let end = without_write().find("# Les membres.").unwrap();
    let gone = format!("{}{}", &without_write()[..start], &without_write()[end..]);
    let gone = gone.replace("send_files = [\"Raid\"]", "send_files = []");
    assert_eq!(write_line(&gone, &state("[\"Raid\"]")), "write = []");
    let taken = gone.replace("\"Membre\"", "\"Raid\"");
    assert_eq!(write_line(&taken, &state("[\"Raid\"]")), "write = []");
    let both = state("[\"Membre\", \"Raid\"]");
    assert_eq!(write_line(&taken, &both), "write = [\"Raid\"]");
}

/// A role without identifier is the one of its name or of its kind.
#[test]
fn a_role_without_identifier_is_recognized() {
    let file = without_write()
        .replace("id = 64\n", "")
        .replace("id = 63\n", "")
        .replace("\"Tout le monde\"", "\"Tous\"")
        .replace("name = \"Membre\"", "name = \"membre\"");
    let state = state("[\"Membre\", \"Tout le monde\"]");
    assert_eq!(write_line(&file, &state), "write = [\"Tous\", \"membre\"]");
}
