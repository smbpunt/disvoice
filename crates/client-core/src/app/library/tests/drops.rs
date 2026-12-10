//! F178: drops with no effect or at the limit (folder deleted or collapsed,
//! "Favorites", card already in place).

use super::{Destination, Library, Section, SortMode, known, name};

/// A deleted folder no longer receives anything; a collapsed folder receives the
/// card and stays collapsed.
#[test]
fn dropping_on_a_deleted_or_collapsed_folder() {
    let mut library = Library::default();
    let servers = known(&["a", "b"]);
    let gone = library.create_folder(name("Ancien"));
    library.delete_folder(gone);
    let (_, changed) = library.drop_server(&servers[0], Destination::Folder(gone), &servers);
    assert!(!changed);
    assert_eq!(library.folder_of(&servers[0]), None);
    let jeux = library.create_folder(name("Jeux"));
    library.toggle_collapsed(jeux);
    let (_, changed) = library.drop_server(&servers[0], Destination::Folder(jeux), &servers);
    assert!(changed);
    assert_eq!(library.folder_of(&servers[0]), Some(jeux));
    assert!(library.folder(jeux).unwrap().collapsed);
}

/// In manual order, dropping on a card of "Favorites" or on a card
/// of a folder that no longer exists changes neither the section nor the order.
#[test]
fn dropping_on_a_favorite_or_a_vanished_folder_card_does_nothing() {
    let mut library = Library::default();
    library.set_sort(SortMode::Manual);
    let servers = known(&["a", "b", "c"]);
    let jeux = library.create_folder(name("Jeux"));
    library.toggle_favorite(&servers[0]);
    let on_a = |section| Destination::Card(servers[0].clone(), section);
    let (_, changed) = library.drop_server(&servers[2], on_a(Section::Favorites), &servers);
    assert!(!changed, "\"Favorites\" is not a drop target");
    assert_eq!(library.manual_order(&servers), servers);
    assert_eq!(library.folder_of(&servers[2]), None);
    library.delete_folder(jeux);
    let (_, changed) = library.drop_server(&servers[2], on_a(Section::Folder(jeux)), &servers);
    assert!(!changed, "dossier disparu");
    assert_eq!(library.manual_order(&servers), servers);
    assert_eq!(library.folder_of(&servers[2]), None);
}

/// In manual order, dropping a card on its neighbor, which it already precedes,
/// changes nothing and writes nothing, even before any other drop.
#[test]
fn dropping_on_the_next_card_changes_nothing() {
    let mut library = Library::default();
    library.set_sort(SortMode::Manual);
    let servers = known(&["a", "b", "c"]);
    let before = library.clone();
    let on_b = Destination::Card(servers[1].clone(), Section::Unfiled);
    let (_, changed) = library.drop_server(&servers[0], on_b, &servers);
    assert!(!changed);
    assert_eq!(library, before);
}
