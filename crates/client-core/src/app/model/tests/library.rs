//! "Your servers" in the model (F173 to F179): displayed sections and cards,
//! tab actions, name field, saving of the
//! arrangement, removed server.

use disvoice_protocol::Role;

use super::{Harness, saved};
use crate::app::command::{Command, Origin};
use crate::app::inline_edit::EditTarget;
use crate::app::intent::{DropTarget, Field, GestureIntent, Intent, LibraryIntent};
use crate::app::library::{FolderId, Library, Section, SortMode};
use crate::app::view::{LibraryView, MainView};
use crate::servers::ServerId;

const A: ServerId = ServerId(1);
const B: ServerId = ServerId(2);
const C: ServerId = ServerId(3);

/// Three servers: "Alpha" and "Bravo" connected (Alpha has 2 unreads),
/// the third connecting; "Your servers" is open.
pub(super) fn three_servers() -> Harness {
    let mut harness = Harness::new();
    harness.connect(1, "Alpha", Role::Member);
    harness.connect_in_background(2, "Bravo", Role::Member);
    harness.model.saved.add(saved("serveur3.example.org"));
    harness
        .model
        .server_added(saved("serveur3.example.org"), Origin::Saved, Ok(C));
    harness.intent(Intent::OpenServers);
    harness
}

pub(super) fn library(harness: &Harness) -> LibraryView {
    match harness.view().main {
        MainView::Servers(library) => *library,
        other => panic!("\"Your servers\" expected, got {other:?}"),
    }
}

pub(super) fn act(harness: &mut Harness, intent: LibraryIntent) -> Vec<Command> {
    harness.intent(Intent::Library(intent))
}

/// The pencil of this folder (F568).
pub(super) fn rename(harness: &mut Harness, folder: FolderId) -> Vec<Command> {
    let target = EditTarget::Folder(folder);
    harness.intent(Intent::Gesture(GestureIntent::EditName(target)))
}

/// The saved arrangement, if it was saved.
pub(super) fn saved_library(commands: &[Command]) -> Option<&Library> {
    commands.iter().find_map(|command| match command {
        Command::SaveLibrary(library) => Some(&**library),
        _ => None,
    })
}

/// F173, F174: all the servers, connected or not, in "No
/// folder"; the sentence under the title; what each card shows.
#[test]
fn every_server_has_a_card() {
    let harness = three_servers();
    let view = library(&harness);
    assert_eq!(
        view.summary,
        "3 serveurs rangés dans 0 dossier. Glissez une carte pour la déplacer."
    );
    assert!(view.favorites.is_empty());
    assert!(view.folders.is_empty());
    let cards: Vec<(&str, &str)> = view
        .unfiled
        .iter()
        .map(|card| (card.name.as_str(), card.meta.as_str()))
        .collect();
    // "Activity" sort: unreads first, the unconnected server
    // last, with its state.
    assert_eq!(
        cards,
        [
            ("Alpha", "2 non lus"),
            ("Bravo", "2 non lus"),
            ("serveur3.example.org:7443", "Connexion…"),
        ]
    );
    assert!(view.unfiled.iter().all(|card| !card.favorite));
    // Pill of the voice in progress; none for an unconnected server.
    let voice: Vec<Option<&str>> = view
        .unfiled
        .iter()
        .map(|card| card.in_voice.as_deref())
        .collect();
    assert_eq!(voice, [Some("1 en vocal"), Some("1 en vocal"), None]);
}

/// F174: a click on a card opens the server.
#[test]
fn a_card_opens_its_server() {
    let mut harness = three_servers();
    harness.intent(Intent::SelectServer(B));
    assert_eq!(harness.server_view().name, "Bravo");
}

/// F175: the star makes it a favorite, saved; the card also stays in
/// its section.
#[test]
fn the_star_toggles_a_favorite() {
    let mut harness = three_servers();
    let commands = act(&mut harness, LibraryIntent::ToggleFavorite(B));
    let saved = saved_library(&commands).expect("arrangement saved");
    assert_eq!(saved, &harness.model.shelf.library);
    let view = library(&harness);
    assert_eq!(view.favorites.len(), 1);
    assert!(view.favorites[0].favorite);
    assert_eq!(view.favorites[0].server, B);
    assert_eq!(view.unfiled.len(), 3);
    act(&mut harness, LibraryIntent::ToggleFavorite(B));
    assert!(library(&harness).favorites.is_empty());
}

/// F176: "New folder" opens for renaming, the field has focus;
/// Enter validates a name, refuses an empty name, Esc abandons.
#[test]
fn a_new_folder_opens_in_rename() {
    let mut harness = three_servers();
    assert!(saved_library(&act(&mut harness, LibraryIntent::NewFolder)).is_some());
    let view = harness.view();
    assert_eq!(view.focus, Some(Field::Rename));
    let name = view.field(Field::Rename).expect("name field");
    assert_eq!(name.text, "Nouveau dossier");
    harness.intent(Intent::Edit(Field::Rename, "   ".into()));
    assert!(harness.intent(Intent::Submit(Field::Rename)).is_empty());
    let folder = &library(&harness).folders[0];
    let error = folder
        .name
        .editing
        .as_ref()
        .and_then(|editing| editing.error.clone());
    assert_eq!(
        error.as_deref(),
        Some("Le nom du dossier doit faire de 1 à 32 caractères, sur une ligne")
    );
    harness.intent(Intent::Edit(Field::Rename, " Jeux ".into()));
    let commands = harness.intent(Intent::Submit(Field::Rename));
    assert!(saved_library(&commands).is_some());
    let folder = &library(&harness).folders[0];
    assert_eq!(folder.name.text, "Jeux");
    assert_eq!(folder.name.editing, None);
    assert_eq!(harness.view().focus, None);
    // Esc abandons a renaming.
    rename(&mut harness, folder.id);
    harness.intent(Intent::Edit(Field::Rename, "Autre".into()));
    harness.intent(Intent::Cancel);
    let folder = &library(&harness).folders[0];
    assert_eq!(
        (folder.name.text.as_str(), &folder.name.editing),
        ("Jeux", &None)
    );
}

/// F176: the menu opens and closes; "Delete folder", once confirmed (F570),
/// puts its servers back in "No folder", without a window.
#[test]
fn the_folder_menu_and_deletion() {
    let mut harness = three_servers();
    act(&mut harness, LibraryIntent::NewFolder);
    harness.intent(Intent::Submit(Field::Rename));
    let folder = library(&harness).folders[0].id;
    act(
        &mut harness,
        LibraryIntent::Drop(A, DropTarget::Folder(folder)),
    );
    act(&mut harness, LibraryIntent::ToggleMenu(folder));
    assert!(library(&harness).folders[0].menu_open);
    act(&mut harness, LibraryIntent::ToggleMenu(folder));
    assert!(!library(&harness).folders[0].menu_open);
    act(&mut harness, LibraryIntent::ToggleMenu(folder));
    harness.intent(Intent::OpenHome);
    harness.intent(Intent::OpenServers);
    assert!(
        !library(&harness).folders[0].menu_open,
        "closed by another action"
    );
    assert_eq!(library(&harness).folders[0].cards.len(), 1);
    let commands = act(&mut harness, LibraryIntent::DeleteFolder(folder));
    assert!(saved_library(&commands).is_some());
    assert!(harness.model.modals.front().is_none(), "no confirmation");
    let view = library(&harness);
    assert!(view.folders.is_empty());
    assert_eq!(view.unfiled.len(), 3);
}

/// F177, F178: sorting and drops go through the model; dropping on
/// the zone creates a folder in renaming.
#[test]
fn sort_and_drops() {
    let mut harness = three_servers();
    assert!(saved_library(&act(&mut harness, LibraryIntent::Sort(SortMode::Manual))).is_some());
    assert_eq!(library(&harness).sort, SortMode::Manual);
    let target = DropTarget::Card(A, Section::Unfiled);
    act(&mut harness, LibraryIntent::Drop(C, target));
    let order: Vec<ServerId> = library(&harness)
        .unfiled
        .iter()
        .map(|card| card.server)
        .collect();
    assert_eq!(order, [C, A, B]);
    act(&mut harness, LibraryIntent::Drop(B, DropTarget::NewFolder));
    let view = library(&harness);
    assert_eq!(view.folders.len(), 1);
    assert_eq!(view.folders[0].cards[0].server, B);
    assert!(view.folders[0].name.editing.is_some());
}

/// F179: a removed server disappears from the arrangement, saved; at
/// launch, what designates an unknown server is ignored.
#[test]
fn a_removed_server_leaves_the_library() {
    let mut harness = three_servers();
    act(&mut harness, LibraryIntent::ToggleFavorite(B));
    harness.intent(Intent::RemoveServer(B));
    let commands = harness.intent(Intent::ConfirmRemoveServer);
    let saved = saved_library(&commands).expect("arrangement saved");
    assert!(!saved.is_favorite(&"serveur2.example.org".parse().unwrap()));
    assert!(library(&harness).favorites.is_empty());
    // Removing a server that was not arranged writes nothing.
    harness.intent(Intent::RemoveServer(C));
    assert!(saved_library(&harness.intent(Intent::ConfirmRemoveServer)).is_none());
    // Read back at launch: the entry of a server that is no longer in the
    // list is ignored.
    let mut stale = Library::default();
    stale.toggle_favorite(&"serveur2.example.org".parse().unwrap());
    stale.toggle_favorite(&"serveur1.example.org".parse().unwrap());
    harness.model.set_library(stale);
    let view = library(&harness);
    assert_eq!(view.favorites.len(), 1);
    assert_eq!(view.favorites[0].server, A);
}
