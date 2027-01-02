//! Recognition of the blocks without identifier, without file or database.

use super::*;
use crate::channel_settings::fixtures::STARTING_DEFAULTS;
use crate::config::parse;

const BASE: &str = "config_version = 3\nname = \"S\"\nmax_users = 10\nadmins = []\n\
    [network]\nbind_address = \"127.0.0.1\"\nwebsocket_port = 1\naudio_port = 2\n";

fn doc(blocks: &str) -> ConfigDocument {
    parse(&format!("{BASE}{STARTING_DEFAULTS}{blocks}")).unwrap()
}

/// Channel outside any category; `id` 0: without identifier.
fn channel(id: u64, name: &str, more: &str) -> String {
    format!("[[channels]]\n{}", fields(id, name, more))
}

fn inside(id: u64, name: &str, more: &str) -> String {
    format!("[[categories.channels]]\n{}", fields(id, name, more))
}

fn category(id: u64, name: &str) -> String {
    format!("[[categories]]\n{}name = \"{name}\"\n", line(id))
}

fn fields(id: u64, name: &str, more: &str) -> String {
    format!("{}name = \"{name}\"\ntype = \"text\"\n{more}", line(id))
}

fn line(id: u64) -> String {
    match id {
        0 => String::new(),
        id => format!("id = {id}\n"),
    }
}

const CLOSED: &str = "view = []\n";

/// `file` next to `synced`, none of whose identifiers were ever written.
fn recognized(file: &str, synced: &str) -> ConfigDocument {
    let synced = doc(synced);
    with_unwritten(&doc(file), &synced, &Ids::of(&synced)).unwrap()
}

#[test]
fn a_block_keeps_its_element_when_its_settings_change() {
    let found = recognized(&channel(0, "a", CLOSED), &channel(5, "a", ""));
    assert_eq!(found, doc(&channel(5, "a", CLOSED)));
}

/// Put before the first one, the new one does not take its history.
#[test]
fn a_second_block_of_the_same_name_is_a_new_one() {
    let synced = channel(5, "a", "");
    let after = channel(0, "a", "") + &channel(0, "a", CLOSED);
    let found = recognized(&after, &synced);
    assert_eq!(
        found,
        doc(&(channel(5, "a", "") + &channel(0, "a", CLOSED)))
    );
    let before = channel(0, "a", CLOSED) + &channel(0, "a", "");
    let found = recognized(&before, &synced);
    assert_eq!(
        found,
        doc(&(channel(0, "a", CLOSED) + &channel(5, "a", "")))
    );
}

#[test]
fn a_block_moved_to_another_category_is_the_same() {
    let synced = channel(5, "a", "") + &category(2, "c") + &inside(6, "b", "");
    let file = category(0, "c") + &inside(0, "a", "") + &inside(0, "b", "");
    let expected = category(2, "c") + &inside(5, "a", "") + &inside(6, "b", "");
    assert_eq!(recognized(&file, &synced), doc(&expected));
}

/// Without its line « id », a block whose identifier was in the file is a new
/// channel: this is how an admin asks for one.
#[test]
fn a_block_that_lost_its_identifier_is_a_new_one() {
    let (synced, file) = (doc(&channel(5, "a", "")), doc(&channel(0, "a", "")));
    let found = with_unwritten(&file, &synced, &Ids::default()).unwrap();
    assert_eq!(found, file);
}

/// An admin may write an identifier that the server could not write.
#[test]
fn an_identifier_is_given_once() {
    let synced = channel(5, "a", "");
    let file = channel(5, "b", "") + &channel(0, "a", "");
    assert_eq!(recognized(&file, &synced), doc(&file));
}

/// Stopped between the database and the record: only what is exactly in the
/// database is recognized. What a client created under the same name, with other
/// settings, does not receive those of the file.
#[test]
fn only_exact_twins_are_found_in_the_database() {
    let synced = doc(&channel(5, "a", ""));
    let known = Ids::of(&synced);
    let file = doc(&(channel(5, "a", "") + &channel(0, "n", CLOSED)));
    let created = doc(&(channel(5, "a", "") + &channel(7, "n", CLOSED)));
    assert_eq!(
        with_already_created(&file, &known, &created).unwrap(),
        created
    );
    let other = doc(&(channel(5, "a", "") + &channel(7, "n", "")));
    assert_eq!(with_already_created(&file, &known, &other).unwrap(), file);
    // The first one is known: it is not taken for the second one.
    let second = doc(&(channel(5, "a", "") + &channel(0, "a", "")));
    assert_eq!(
        with_already_created(&second, &known, &synced).unwrap(),
        second
    );
}

/// What was kept though its block was removed is found again when the block comes
/// back, changed or not.
#[test]
fn what_is_kept_stays_known() {
    let synced = doc(&(channel(5, "a", "") + &category(2, "c") + &inside(6, "b", CLOSED)));
    let kept = Ids {
        channels: [5, 6].map(|id| ChannelId::new(id).unwrap()).into(),
        ..Ids::default()
    };
    let file = doc(&(channel(7, "n", "") + &category(2, "c")));
    let expected = channel(7, "n", "") + &channel(5, "a", "") + &category(2, "c");
    let expected = doc(&(expected + &inside(6, "b", CLOSED)));
    assert_eq!(with_kept(&file, &synced, &kept), expected);
    let gone = doc(&channel(7, "n", ""));
    let expected = channel(7, "n", "") + &channel(5, "a", "") + &channel(6, "b", CLOSED);
    assert_eq!(with_kept(&gone, &synced, &kept), doc(&expected));
}
