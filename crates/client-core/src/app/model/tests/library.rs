//! « Vos serveurs » dans le modèle (F173 à F179) : sections et cartes
//! affichées, actions de l'onglet, champ du nom, enregistrement du
//! rangement, serveur retiré.

use disvoice_protocol::Role;

use super::{Harness, saved};
use crate::app::command::{Command, Origin};
use crate::app::intent::{DropTarget, Field, Intent, LibraryIntent};
use crate::app::library::{Library, Section, SortMode};
use crate::app::view::{LibraryView, MainView};
use crate::servers::ServerId;

const A: ServerId = ServerId(1);
const B: ServerId = ServerId(2);
const C: ServerId = ServerId(3);

/// Trois serveurs : « Alpha » et « Bravo » connectés (Alpha a 2 non-lus),
/// le troisième en connexion ; « Vos serveurs » est ouvert.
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
        other => panic!("« Vos serveurs » attendu, reçu {other:?}"),
    }
}

pub(super) fn act(harness: &mut Harness, intent: LibraryIntent) -> Vec<Command> {
    harness.intent(Intent::Library(intent))
}

/// Le rangement enregistré, s'il l'a été.
pub(super) fn saved_library(commands: &[Command]) -> Option<&Library> {
    commands.iter().find_map(|command| match command {
        Command::SaveLibrary(library) => Some(&**library),
        _ => None,
    })
}

/// F173, F174 : tous les serveurs, connectés ou non, dans « Sans
/// dossier » ; la phrase sous le titre ; ce que montre chaque carte.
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
    // Tri « Activité » : non-lus d'abord, le serveur non connecté en
    // dernier, avec son état.
    assert_eq!(
        cards,
        [
            ("Alpha", "2 non lus"),
            ("Bravo", "2 non lus"),
            ("serveur3.example.org:7443", "Connexion…"),
        ]
    );
    assert!(view.unfiled.iter().all(|card| !card.favorite));
    // Pastille du vocal en cours ; aucune pour un serveur non connecté.
    let voice: Vec<Option<&str>> = view
        .unfiled
        .iter()
        .map(|card| card.in_voice.as_deref())
        .collect();
    assert_eq!(voice, [Some("1 en vocal"), Some("1 en vocal"), None]);
}

/// F174 : un clic sur une carte ouvre le serveur.
#[test]
fn a_card_opens_its_server() {
    let mut harness = three_servers();
    harness.intent(Intent::SelectServer(B));
    assert_eq!(harness.server_view().name, "Bravo");
}

/// F175 : l'étoile met en favori, enregistré ; la carte reste aussi dans
/// sa section.
#[test]
fn the_star_toggles_a_favorite() {
    let mut harness = three_servers();
    let commands = act(&mut harness, LibraryIntent::ToggleFavorite(B));
    let saved = saved_library(&commands).expect("rangement enregistré");
    assert_eq!(saved, &harness.model.shelf.library);
    let view = library(&harness);
    assert_eq!(view.favorites.len(), 1);
    assert!(view.favorites[0].favorite);
    assert_eq!(view.favorites[0].server, B);
    assert_eq!(view.unfiled.len(), 3);
    act(&mut harness, LibraryIntent::ToggleFavorite(B));
    assert!(library(&harness).favorites.is_empty());
}

/// F176 : « Nouveau dossier » s'ouvre en renommage, le champ a la main ;
/// Entrée valide un nom, refuse un nom vide, Échap abandonne.
#[test]
fn a_new_folder_opens_in_rename() {
    let mut harness = three_servers();
    assert!(saved_library(&act(&mut harness, LibraryIntent::NewFolder)).is_some());
    let view = harness.view();
    assert_eq!(view.focus, Some(Field::FolderName));
    let name = view.field(Field::FolderName).expect("champ du nom");
    assert_eq!(name.text, "Nouveau dossier");
    harness.intent(Intent::Edit(Field::FolderName, "   ".into()));
    assert!(harness.intent(Intent::Submit(Field::FolderName)).is_empty());
    let folder = &library(&harness).folders[0];
    let error = folder
        .renaming
        .as_ref()
        .and_then(|renaming| renaming.error.clone());
    assert_eq!(
        error.as_deref(),
        Some("Le nom du dossier doit faire de 1 à 32 caractères, sur une ligne")
    );
    harness.intent(Intent::Edit(Field::FolderName, " Jeux ".into()));
    let commands = harness.intent(Intent::Submit(Field::FolderName));
    assert!(saved_library(&commands).is_some());
    let folder = &library(&harness).folders[0];
    assert_eq!(folder.name, "Jeux");
    assert_eq!(folder.renaming, None);
    assert_eq!(harness.view().focus, None);
    // Échap abandonne un renommage.
    act(&mut harness, LibraryIntent::StartRename(folder.id));
    harness.intent(Intent::Edit(Field::FolderName, "Autre".into()));
    harness.intent(Intent::Cancel);
    let folder = &library(&harness).folders[0];
    assert_eq!((folder.name.as_str(), &folder.renaming), ("Jeux", &None));
}

/// F176 : le menu s'ouvre et se ferme ; « Supprimer le dossier » remet
/// ses serveurs dans « Sans dossier », sans confirmation.
#[test]
fn the_folder_menu_and_deletion() {
    let mut harness = three_servers();
    act(&mut harness, LibraryIntent::NewFolder);
    harness.intent(Intent::Submit(Field::FolderName));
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
        "fermé par une autre action"
    );
    assert_eq!(library(&harness).folders[0].cards.len(), 1);
    let commands = act(&mut harness, LibraryIntent::DeleteFolder(folder));
    assert!(saved_library(&commands).is_some());
    assert!(
        harness.model.modals.front().is_none(),
        "pas de confirmation"
    );
    let view = library(&harness);
    assert!(view.folders.is_empty());
    assert_eq!(view.unfiled.len(), 3);
}

/// F177, F178 : le tri et les dépôts passent par le modèle ; déposer sur
/// la zone crée un dossier en renommage.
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
    assert!(view.folders[0].renaming.is_some());
}

/// F179 : un serveur retiré disparaît du rangement, enregistré ; au
/// lancement, ce qui désigne un serveur inconnu est ignoré.
#[test]
fn a_removed_server_leaves_the_library() {
    let mut harness = three_servers();
    act(&mut harness, LibraryIntent::ToggleFavorite(B));
    harness.intent(Intent::RemoveServer(B));
    let commands = harness.intent(Intent::ConfirmRemoveServer);
    let saved = saved_library(&commands).expect("rangement enregistré");
    assert!(!saved.is_favorite(&"serveur2.example.org".parse().unwrap()));
    assert!(library(&harness).favorites.is_empty());
    // Retirer un serveur qui n'était pas rangé n'écrit rien.
    harness.intent(Intent::RemoveServer(C));
    assert!(saved_library(&harness.intent(Intent::ConfirmRemoveServer)).is_none());
    // Relu au lancement : l'entrée d'un serveur qui n'est plus dans la
    // liste est ignorée.
    let mut stale = Library::default();
    stale.toggle_favorite(&"serveur2.example.org".parse().unwrap());
    stale.toggle_favorite(&"serveur1.example.org".parse().unwrap());
    harness.model.set_library(stale);
    let view = library(&harness);
    assert_eq!(view.favorites.len(), 1);
    assert_eq!(view.favorites[0].server, A);
}
