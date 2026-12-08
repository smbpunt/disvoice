//! « Vos serveurs » dans le modèle (F176) : couleur, repli, Échap avec le
//! menu ouvert, et renommage clos quand le champ perd la main.

use super::library::{act, library, saved_library, three_servers};
use crate::app::intent::{Field, Intent, LibraryIntent};
use crate::app::library::FolderId;
use crate::app::monogram::Tint;
use crate::servers::ServerId;

/// « Nouveau dossier », nom validé tel quel ; rend le dossier.
fn new_folder(harness: &mut super::Harness) -> FolderId {
    act(harness, LibraryIntent::NewFolder);
    harness.intent(Intent::Submit(Field::FolderName));
    library(harness).folders.last().expect("dossier créé").id
}

/// Noms des dossiers, et celui qui est en renommage.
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

/// La couleur choisie dans le menu et le repli changent le dossier et
/// sont enregistrés ; la même couleur n'écrit rien.
#[test]
fn color_and_collapse_are_saved() {
    let mut harness = three_servers();
    let folder = new_folder(&mut harness);
    let commands = act(&mut harness, LibraryIntent::SetColor(folder, Tint::Violet));
    let saved = saved_library(&commands).expect("couleur enregistrée");
    assert_eq!(
        saved.folder(folder).map(|folder| folder.color),
        Some(Tint::Violet)
    );
    assert_eq!(library(&harness).folders[0].color, Tint::Violet);
    let again = act(&mut harness, LibraryIntent::SetColor(folder, Tint::Violet));
    assert!(saved_library(&again).is_none(), "même couleur");
    let commands = act(&mut harness, LibraryIntent::ToggleCollapsed(folder));
    let saved = saved_library(&commands).expect("repli enregistré");
    assert_eq!(
        saved.folder(folder).map(|folder| folder.collapsed),
        Some(true)
    );
    assert!(library(&harness).folders[0].collapsed);
    act(&mut harness, LibraryIntent::ToggleCollapsed(folder));
    assert!(!library(&harness).folders[0].collapsed);
}

/// Échap avec le menu ouvert pendant un renommage ferme le menu seul ; un
/// second Échap abandonne le renommage.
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
    let renaming = view.renaming.as_ref().expect("renommage gardé");
    assert_eq!(renaming.name.text, "Jeux");
    harness.intent(Intent::Cancel);
    assert_eq!(names(&harness), (vec!["Nouveau dossier".into()], None));
}

/// Échap avec le menu ouvert, sans renommage : le menu se ferme, rien
/// n'est écrit.
#[test]
fn escape_closes_an_open_menu() {
    let mut harness = three_servers();
    let folder = new_folder(&mut harness);
    act(&mut harness, LibraryIntent::ToggleMenu(folder));
    assert!(library(&harness).folders[0].menu_open);
    assert!(harness.intent(Intent::Cancel).is_empty());
    assert!(!library(&harness).folders[0].menu_open);
}

/// Quitter l'onglet ou ouvrir un serveur clôt le renommage : un nom
/// acceptable est validé et enregistré, un nom refusé est abandonné.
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
    assert!(saved_library(&commands).is_none(), "nom refusé");
    harness.intent(Intent::OpenServers);
    assert_eq!(names(&harness), (vec!["Jeux".into()], None));
}

/// Une fenêtre bloquante, ou un autre renommage, clôt le renommage en
/// cours, validé.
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
