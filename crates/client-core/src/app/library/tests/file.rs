//! F179 : `library.json`, relu après relance, abîmé toléré.

use super::super::file::{LIBRARY_BACKUP, LIBRARY_FILE};
use super::{Library, SortMode, Tint, known, name};
use crate::app::library::{Destination, Section};

/// Rangement complet : favori, deux dossiers (dont un replié et coloré),
/// ordre manuel.
fn arranged() -> Library {
    let mut library = Library::default();
    let servers = known(&["a", "b", "c"]);
    let jeux = library.create_folder(name("Jeux"));
    let travail = library.create_folder(name("Travail"));
    library.set_color(travail, Tint::Green);
    library.toggle_collapsed(travail);
    library.set_sort(SortMode::Manual);
    library.drop_server(&servers[0], Destination::Folder(jeux), &servers);
    library.drop_server(&servers[1], Destination::Folder(jeux), &servers);
    library.drop_server(&servers[2], Destination::Folder(travail), &servers);
    let on_a = Destination::Card(servers[0].clone(), Section::Folder(jeux));
    library.drop_server(&servers[1], on_a, &servers);
    library.toggle_favorite(&servers[2]);
    library
}

#[test]
fn the_library_survives_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(Library::load(dir.path()).unwrap(), Library::default());
    let library = arranged();
    library.save(dir.path()).unwrap();
    assert_eq!(Library::load(dir.path()).unwrap(), library);
}

/// Un fichier qui n'est pas du JSON, ou d'une autre version, donne une
/// erreur ; l'appelant repart d'un rangement vide.
#[test]
fn a_broken_file_gives_an_empty_library() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(LIBRARY_FILE);
    std::fs::write(&path, "{ pas du json").unwrap();
    assert!(Library::load(dir.path()).is_err());
    assert_eq!(Library::load_or_default(dir.path()), Library::default());
    std::fs::write(&path, r#"{"version":2}"#).unwrap();
    assert!(Library::load(dir.path()).is_err());
}

/// Un fichier illisible est copié à côté avant d'être réécrit : ni un JSON
/// cassé ni une version inconnue ne se perdent au premier changement.
#[test]
fn a_broken_file_is_kept_aside() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(LIBRARY_FILE);
    let backup = dir.path().join(LIBRARY_BACKUP);
    for broken in [
        "{ pas du json",
        r#"{"version":2,"favorites":["a.example.org"]}"#,
    ] {
        std::fs::write(&path, broken).unwrap();
        let library = Library::load_or_default(dir.path());
        library.save(dir.path()).unwrap();
        assert_eq!(std::fs::read_to_string(&backup).unwrap(), broken);
        assert_eq!(Library::load(dir.path()).unwrap(), Library::default());
    }
    // Un fichier lisible n'est pas copié.
    std::fs::remove_file(&backup).unwrap();
    Library::load_or_default(dir.path());
    assert!(!backup.exists());
}

/// Un serveur écrit plusieurs fois dans l'ordre manuel n'y compte qu'une
/// fois, à sa première place.
#[test]
fn duplicates_in_the_manual_order_are_dropped() {
    let dir = tempfile::tempdir().unwrap();
    let text = r#"{
        "version": 1,
        "sort": "manual",
        "manual": ["c.example.org", "a.example.org", "c.example.org", "a.example.org"]
    }"#;
    std::fs::write(dir.path().join(LIBRARY_FILE), text).unwrap();
    let library = Library::load(dir.path()).unwrap();
    let servers = known(&["a", "b", "c"]);
    assert_eq!(library.manual_order(&servers), known(&["c", "a", "b"]));
    library.save(dir.path()).unwrap();
    assert_eq!(Library::load(dir.path()).unwrap(), library);
}

/// Une valeur illisible ne fait perdre qu'elle-même : adresse invalide,
/// dossier au nom refusé ou mal formé, couleur ou tri inconnus ; un
/// serveur rangé deux fois reste dans le premier dossier.
#[test]
fn damaged_entries_are_skipped() {
    let dir = tempfile::tempdir().unwrap();
    let text = r#"{
        "version": 1,
        "sort": "aléatoire",
        "favorites": ["a.example.org", "pas une adresse:99999", 3],
        "manual": "rien",
        "folders": [
            {"name": "", "servers": ["c.example.org"]},
            {"name": "Jeux", "color": "fuchsia", "servers": ["a.example.org", "b.example.org"]},
            42,
            {"name": "Travail", "collapsed": true, "servers": ["b.example.org", "c.example.org"]}
        ]
    }"#;
    std::fs::write(dir.path().join(LIBRARY_FILE), text).unwrap();
    let library = Library::load(dir.path()).unwrap();
    let servers = known(&["a", "b", "c"]);
    assert_eq!(library.sort(), SortMode::Activity);
    assert!(library.is_favorite(&servers[0]));
    let folders = library.folders();
    assert_eq!(folders.len(), 2);
    assert_eq!(folders[0].name.as_str(), "Jeux");
    assert_eq!(folders[1].name.as_str(), "Travail");
    assert!(folders[1].collapsed);
    assert_eq!(library.folder_of(&servers[1]), Some(folders[0].id));
    assert_eq!(library.folder_of(&servers[2]), Some(folders[1].id));
    assert_eq!(library.manual_order(&servers), servers);
}
