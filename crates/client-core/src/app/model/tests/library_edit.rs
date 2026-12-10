//! "Your servers" in the model (F176): color, collapse, Esc with the
//! menu open, and renaming closed when the field loses focus.

use super::library::{act, library, saved_library, three_servers};
use crate::app::intent::{Field, Intent, LibraryIntent};
use crate::app::library::FolderId;
use crate::app::monogram::Tint;
use crate::servers::ServerId;

/// "New folder", name validated as is; returns the folder.
fn new_folder(harness: &mut super::Harness) -> FolderId {
    act(harness, LibraryIntent::NewFolder);
    harness.intent(Intent::Submit(Field::FolderName));
    library(harness).folders.last().expect("folder created").id
}

/// Names of the folders, and the one being renamed.
fn names(harness: &super::Harness) -> (Vec<String>, Option<FolderId>) {
    let view = library(harness);
    let renaming = view
        .folders
        .iter()
        .find(|folder| folder.renaming.is_some())
        .map(|folder| folder.id);
    let names = view.folders.into_iter().map(|folder| folder.name).collect();
    (names, renaming)
}

/// The color chosen in the menu and the collapse change the folder and
/// are saved; the same color writes nothing.
#[test]
fn color_and_collapse_are_saved() {
    let mut harness = three_servers();
    let folder = new_folder(&mut harness);
    let commands = act(&mut harness, LibraryIntent::SetColor(folder, Tint::Violet));
    let saved = saved_library(&commands).expect("color saved");
    assert_eq!(
        saved.folder(folder).map(|folder| folder.color),
        Some(Tint::Violet)
    );
    assert_eq!(library(&harness).folders[0].color, Tint::Violet);
    let again = act(&mut harness, LibraryIntent::SetColor(folder, Tint::Violet));
    assert!(saved_library(&again).is_none(), "same color");
    let commands = act(&mut harness, LibraryIntent::ToggleCollapsed(folder));
    let saved = saved_library(&commands).expect("collapse saved");
    assert_eq!(
        saved.folder(folder).map(|folder| folder.collapsed),
        Some(true)
    );
    assert!(library(&harness).folders[0].collapsed);
    act(&mut harness, LibraryIntent::ToggleCollapsed(folder));
    assert!(!library(&harness).folders[0].collapsed);
}

/// Esc with the menu open during a renaming closes the menu alone; a
/// second Esc abandons the renaming.
#[test]
fn escape_closes_the_menu_before_the_rename() {
    let mut harness = three_servers();
    act(&mut harness, LibraryIntent::NewFolder);
    let folder = library(&harness).folders[0].id;
    harness.intent(Intent::Edit(Field::FolderName, "Jeux".into()));
    act(&mut harness, LibraryIntent::ToggleMenu(folder));
    harness.intent(Intent::Cancel);
    let view = &library(&harness).folders[0];
    assert!(!view.menu_open);
    let renaming = view.renaming.as_ref().expect("renaming kept");
    assert_eq!(renaming.name.text, "Jeux");
    harness.intent(Intent::Cancel);
    assert_eq!(names(&harness), (vec!["Nouveau dossier".into()], None));
}

/// Esc with the menu open, without renaming: the menu closes, nothing
/// is written.
#[test]
fn escape_closes_an_open_menu() {
    let mut harness = three_servers();
    let folder = new_folder(&mut harness);
    act(&mut harness, LibraryIntent::ToggleMenu(folder));
    assert!(library(&harness).folders[0].menu_open);
    assert!(harness.intent(Intent::Cancel).is_empty());
    assert!(!library(&harness).folders[0].menu_open);
}

/// Leaving the tab or opening a server closes the renaming: an acceptable
/// name is validated and saved, a refused name is abandoned.
#[test]
fn leaving_the_tab_ends_the_rename() {
    let mut harness = three_servers();
    act(&mut harness, LibraryIntent::NewFolder);
    harness.intent(Intent::Edit(Field::FolderName, "Jeux".into()));
    let commands = harness.intent(Intent::OpenHome);
    assert!(saved_library(&commands).is_some());
    harness.intent(Intent::OpenServers);
    assert_eq!(names(&harness), (vec!["Jeux".into()], None));
    let folder = library(&harness).folders[0].id;
    act(&mut harness, LibraryIntent::StartRename(folder));
    harness.intent(Intent::Edit(Field::FolderName, "  ".into()));
    let commands = harness.intent(Intent::SelectServer(ServerId(1)));
    assert!(saved_library(&commands).is_none(), "refused name");
    harness.intent(Intent::OpenServers);
    assert_eq!(names(&harness), (vec!["Jeux".into()], None));
}

/// A blocking window, or another renaming, closes the renaming in
/// progress, validated.
#[test]
fn a_modal_or_another_rename_ends_the_rename() {
    let mut harness = three_servers();
    act(&mut harness, LibraryIntent::NewFolder);
    harness.intent(Intent::Edit(Field::FolderName, "Jeux".into()));
    let commands = harness.intent(Intent::RemoveServer(ServerId(3)));
    assert!(saved_library(&commands).is_some());
    assert!(harness.model.modals.front().is_some());
    harness.intent(Intent::Cancel);
    assert_eq!(names(&harness), (vec!["Jeux".into()], None));
    let first = library(&harness).folders[0].id;
    act(&mut harness, LibraryIntent::StartRename(first));
    harness.intent(Intent::Edit(Field::FolderName, "Un".into()));
    let commands = act(&mut harness, LibraryIntent::NewFolder);
    let second = library(&harness).folders[1].id;
    assert!(saved_library(&commands).is_some());
    assert_eq!(
        names(&harness),
        (vec!["Un".into(), "Nouveau dossier".into()], Some(second))
    );
    harness.intent(Intent::Edit(Field::FolderName, "Deux".into()));
    let commands = act(&mut harness, LibraryIntent::StartRename(first));
    assert!(saved_library(&commands).is_some());
    assert_eq!(
        names(&harness),
        (vec!["Un".into(), "Deux".into()], Some(first))
    );
}
