//! Pure tests of the arrangement (F173 to F179), without disk: each operation,
//! the three sorts, the drops; the file in `file.rs`.

mod drops;
mod file;
mod sort;

use super::super::home::{Activity, Reach};
use super::super::monogram::Tint;
use super::{Destination, Entry, FolderName, FolderNameError, Library, Section, SortMode};
use crate::address::ServerAddress;

/// Adresse de test.
fn address(name: &str) -> ServerAddress {
    format!("{name}.example.org").parse().unwrap()
}

/// Servers added, in list order.
fn known(names: &[&str]) -> Vec<ServerAddress> {
    names.iter().map(|name| address(name)).collect()
}

fn name(text: &str) -> FolderName {
    FolderName::new(text).unwrap()
}

/// Connected server with no unread, named like its address.
fn quiet(name: &str) -> Entry {
    online(name, Activity::default())
}

fn online(name: &str, activity: Activity) -> Entry {
    Entry {
        address: address(name),
        name: name.to_owned(),
        reach: Reach::Online(activity),
    }
}

/// Names of the cards at the given places.
fn names(entries: &[Entry], places: &[usize]) -> Vec<String> {
    places
        .iter()
        .map(|place| entries[*place].name.clone())
        .collect()
}

/// F176: 1 to 32 characters, on one line, without blanks around.
#[test]
fn folder_names_are_checked() {
    assert_eq!(name("  Jeux ").as_str(), "Jeux");
    assert_eq!(name(&"é".repeat(32)).as_str(), "é".repeat(32));
    assert_eq!(FolderName::new(""), Err(FolderNameError::Empty));
    assert_eq!(FolderName::new("   "), Err(FolderNameError::Empty));
    assert_eq!(
        FolderName::new(&"a".repeat(33)),
        Err(FolderNameError::TooLong)
    );
    assert_eq!(
        FolderName::new("Jeux\nTravail"),
        Err(FolderNameError::MultiLine)
    );
    assert_eq!(FolderName::new("a\tb"), Err(FolderNameError::MultiLine));
    assert_eq!(
        FolderName::new("Jeux\u{2028}Travail"),
        Err(FolderNameError::MultiLine)
    );
    assert_eq!(
        FolderName::new("Jeux\u{2029}Travail"),
        Err(FolderNameError::MultiLine)
    );
}

/// F175: the star adds to the favorites then removes; a favorite stays
/// in its folder and appears in both sections.
#[test]
fn a_favorite_stays_in_its_folder() {
    let mut library = Library::default();
    let jeux = library.create_folder(name("Jeux"));
    let servers = known(&["a", "b"]);
    library.drop_server(&servers[0], Destination::Folder(jeux), &servers);
    library.toggle_favorite(&servers[0]);
    assert!(library.is_favorite(&servers[0]));
    let entries = [quiet("a"), quiet("b")];
    let arranged = library.arrange(&entries);
    assert_eq!(arranged.favorites, [0]);
    assert_eq!(arranged.folders, [(jeux, vec![0])]);
    assert_eq!(arranged.unfiled, [1]);
    library.toggle_favorite(&servers[0]);
    assert!(!library.is_favorite(&servers[0]));
    assert!(library.arrange(&entries).favorites.is_empty());
    assert_eq!(library.folder_of(&servers[0]), Some(jeux));
}

/// F176: create, rename, color, collapse, delete; the servers of a
/// deleted folder go back to "No folder".
#[test]
fn folders_are_created_renamed_colored_collapsed_and_deleted() {
    let mut library = Library::default();
    let first = library.create_folder(name("Nouveau dossier"));
    let second = library.create_folder(name("Nouveau dossier"));
    assert_ne!(first, second, "two folders can have the same name");
    assert_ne!(
        library.folder(first).unwrap().color,
        library.folder(second).unwrap().color
    );
    assert!(!library.folder(first).unwrap().collapsed);
    assert!(library.rename_folder(first, name("Jeux")));
    assert!(!library.rename_folder(first, name("Jeux")), "same name");
    assert_eq!(library.folder(first).unwrap().name.as_str(), "Jeux");
    assert!(library.set_color(first, Tint::Violet));
    assert!(!library.set_color(first, Tint::Violet));
    assert_eq!(library.folder(first).unwrap().color, Tint::Violet);
    assert!(library.toggle_collapsed(first));
    assert!(library.folder(first).unwrap().collapsed);
    let servers = known(&["a"]);
    library.drop_server(&servers[0], Destination::Folder(first), &servers);
    assert!(library.delete_folder(first));
    assert!(!library.delete_folder(first), "already deleted");
    assert_eq!(library.folder_of(&servers[0]), None);
    assert_eq!(library.arrange(&[quiet("a")]).unfiled, [0]);
    assert_eq!(library.folders().len(), 1);
}

/// F176: a server is in one folder at most; dropping it elsewhere takes it
/// out of the first.
#[test]
fn a_server_is_in_one_folder_at_most() {
    let mut library = Library::default();
    let jeux = library.create_folder(name("Jeux"));
    let travail = library.create_folder(name("Travail"));
    let servers = known(&["a"]);
    let (_, moved) = library.drop_server(&servers[0], Destination::Folder(jeux), &servers);
    assert!(moved);
    let (_, moved) = library.drop_server(&servers[0], Destination::Folder(travail), &servers);
    assert!(moved);
    let arranged = library.arrange(&[quiet("a")]);
    assert_eq!(arranged.folders, [(jeux, vec![]), (travail, vec![0])]);
    assert!(arranged.unfiled.is_empty());
    let (_, moved) = library.drop_server(&servers[0], Destination::Unfiled, &servers);
    assert!(moved);
    assert_eq!(library.folder_of(&servers[0]), None);
}

/// F178: the drop zone creates a folder that contains the card.
#[test]
fn the_drop_zone_creates_a_folder() {
    let mut library = Library::default();
    let servers = known(&["a", "b"]);
    let (created, changed) = library.drop_server(
        &servers[1],
        Destination::NewFolder(name("Nouveau dossier")),
        &servers,
    );
    assert!(changed);
    let created = created.unwrap();
    assert_eq!(library.folder_of(&servers[1]), Some(created));
    assert_eq!(library.folders().len(), 1);
}

/// F178: outside manual order, dropping on a card only places it in
/// its section; on a favorite, nothing changes.
#[test]
fn dropping_on_a_card_outside_manual_order_only_files_it() {
    let mut library = Library::default();
    let jeux = library.create_folder(name("Jeux"));
    let servers = known(&["a", "b", "c"]);
    library.drop_server(&servers[0], Destination::Folder(jeux), &servers);
    let drop_on_a = |section| Destination::Card(servers[0].clone(), section);
    let (_, changed) = library.drop_server(&servers[2], drop_on_a(Section::Folder(jeux)), &servers);
    assert!(changed);
    assert_eq!(library.folder_of(&servers[2]), Some(jeux));
    let (_, changed) = library.drop_server(&servers[1], drop_on_a(Section::Favorites), &servers);
    assert!(!changed, "\"Favorites\" is not a folder");
    assert_eq!(library.manual_order(&servers), servers, "order unchanged");
}

/// F178: in manual order, the card is placed just before the one it is
/// dropped on, and takes its section.
#[test]
fn dropping_on_a_card_in_manual_order_places_it_before() {
    let mut library = Library::default();
    library.set_sort(SortMode::Manual);
    let servers = known(&["a", "b", "c"]);
    let before = |target: usize| Destination::Card(servers[target].clone(), Section::Unfiled);
    let (_, changed) = library.drop_server(&servers[2], before(0), &servers);
    assert!(changed);
    assert_eq!(library.manual_order(&servers), known(&["c", "a", "b"]));
    let entries = [quiet("a"), quiet("b"), quiet("c")];
    assert_eq!(
        names(&entries, &library.arrange(&entries).unfiled),
        ["c", "a", "b"]
    );
    let (_, changed) = library.drop_server(&servers[2], before(0), &servers);
    assert!(!changed, "already just before");
    let (_, changed) = library.drop_server(&servers[0], before(0), &servers);
    assert!(!changed, "on itself");
    // Dropped on a card of a folder, it enters it too.
    let jeux = library.create_folder(name("Jeux"));
    library.drop_server(&servers[1], Destination::Folder(jeux), &servers);
    let on_b = Destination::Card(servers[1].clone(), Section::Folder(jeux));
    library.drop_server(&servers[0], on_b, &servers);
    assert_eq!(library.folder_of(&servers[0]), Some(jeux));
    assert_eq!(library.manual_order(&servers), known(&["c", "a", "b"]));
}

/// F179: a removed server disappears from the arrangement; a server added
/// arrives in "No folder", at the end of the manual order; an unknown
/// server is not arranged.
#[test]
fn removed_and_added_servers() {
    let mut library = Library::default();
    let jeux = library.create_folder(name("Jeux"));
    let servers = known(&["a", "b"]);
    library.set_sort(SortMode::Manual);
    library.drop_server(&servers[0], Destination::Folder(jeux), &servers);
    library.toggle_favorite(&servers[0]);
    library.drop_server(
        &servers[1],
        Destination::Card(servers[0].clone(), Section::Folder(jeux)),
        &servers,
    );
    assert!(library.forget(&servers[0]));
    assert!(!library.forget(&servers[0]), "already forgotten");
    assert!(!library.is_favorite(&servers[0]));
    assert_eq!(library.folder_of(&servers[0]), None);
    let now = known(&["b", "c"]);
    assert_eq!(library.manual_order(&now), now, "c arrive en dernier");
    let arranged = library.arrange(&[quiet("b"), quiet("c")]);
    assert_eq!(arranged.folders, [(jeux, vec![0])]);
    assert_eq!(arranged.unfiled, [1]);
    let stranger = address("x");
    let (_, changed) = library.drop_server(&stranger, Destination::Folder(jeux), &now);
    assert!(!changed);
    assert_eq!(library.folder_of(&stranger), None);
}
