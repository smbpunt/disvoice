//! F179: `library.json`, read back after restart, damage tolerated.

use super::super::file::{LIBRARY_BACKUP, LIBRARY_FILE};
use super::{Library, SortMode, Tint, known, name};
use crate::app::library::{Destination, Section};

/// Complete arrangement: favorite, two folders (one collapsed and colored),
/// manual order.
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

/// A file that is not JSON, or of another version, gives an
/// error; the caller starts again from an empty arrangement.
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

/// An unreadable file is copied beside it before being rewritten: neither a broken
/// JSON nor an unknown version is lost on the first change.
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
    // A readable file is not copied.
    std::fs::remove_file(&backup).unwrap();
    Library::load_or_default(dir.path());
    assert!(!backup.exists());
}

/// A server written several times in the manual order counts only once
/// there, at its first place.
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

/// An unreadable value loses only itself: invalid address,
/// folder with a refused or malformed name, unknown color or sort; a
/// server arranged twice stays in the first folder.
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
