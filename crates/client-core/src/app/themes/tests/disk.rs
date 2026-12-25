//! The imported themes in the client folder (F503, F504).

use std::path::Path;

use disvoice_theme::ThemeName;

use super::disk::{FOLDER, forget, load, path, read_picture, save};
use super::file;
use super::library::{Arrival, ImportedId, Library, MAX_IMPORTED, ThemeFault};
use super::samples::{prepared, theme};
use crate::app::interface_prefs::ThemeChoice;

fn id(name: &str) -> ImportedId {
    ImportedId::of(&ThemeName::imported(name).unwrap())
}

/// Names of the themes, in the order of the menu, and why each one cannot be
/// applied.
fn listed(library: &Library) -> Vec<(Option<&str>, Option<ThemeFault>)> {
    let entries = library.entries().iter();
    entries
        .map(|entry| {
            let name = entry.name.as_ref().map(ThemeName::as_str);
            (name, entry.content.as_ref().err().copied())
        })
        .collect()
}

fn files(dir: &Path) -> Vec<String> {
    let entries = std::fs::read_dir(dir.join(FOLDER)).unwrap();
    let mut names: Vec<_> = entries
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

/// F503: themes read back as they were, by name whatever their case; only the
/// image of the chosen one is in memory.
#[test]
fn the_themes_are_read_back() {
    let dir = tempfile::tempdir().unwrap();
    assert!(load(dir.path(), ThemeChoice::System).entries().is_empty());
    let (night, dawn) = (prepared("nuit", Some("a.png")), prepared("Aube", None));
    for theme in [&night, &dawn, &prepared("Zénith", Some("b.png"))] {
        save(dir.path(), theme).unwrap();
    }
    let library = load(dir.path(), ThemeChoice::Imported(night.id()));
    assert_eq!(
        listed(&library),
        [
            (Some("Aube"), None),
            (Some("nuit"), None),
            (Some("Zénith"), None)
        ]
    );
    assert_eq!(library.theme(night.id()), Some(&night.theme));
    let picture = library.picture(night.id()).unwrap();
    assert!(picture.same_file(night.picture.as_ref().unwrap()));
    assert!(library.picture(id("Zénith")).is_none());
    assert_eq!(library.arrival(&night), Arrival::Welcome, "the same");
}

/// F503: one file for each name, whatever its case and its accents; the new
/// one replaces the former, its image included.
#[test]
fn a_theme_of_the_same_name_takes_the_place_of_the_former() {
    let dir = tempfile::tempdir().unwrap();
    let former = prepared("Été", Some("a.png"));
    save(dir.path(), &former).unwrap();
    let new = prepared("ETE", None);
    assert_eq!(new.id(), former.id());
    let library = load(dir.path(), ThemeChoice::System);
    assert_eq!(library.arrival(&new), Arrival::Replaces);
    save(dir.path(), &new).unwrap();
    assert_eq!(files(dir.path()).len(), 1);
    let library = load(dir.path(), ThemeChoice::Imported(new.id()));
    assert_eq!(listed(&library), [(Some("ETE"), None)]);
    assert!(library.picture(new.id()).is_none());
}

/// F503: a disk that refuses leaves the former theme whole, and nothing of the
/// new one.
#[test]
fn a_refused_writing_keeps_the_former_theme() {
    let dir = tempfile::tempdir().unwrap();
    let former = prepared("Nuit", None);
    save(dir.path(), &former).unwrap();
    // In the way of the file being written.
    let blocked = path(dir.path(), former.id()).with_extension("tmp");
    std::fs::create_dir(&blocked).unwrap();
    save(dir.path(), &prepared("Nuit", Some("a.png"))).unwrap_err();
    std::fs::remove_dir(&blocked).unwrap();
    let library = load(dir.path(), ThemeChoice::System);
    assert_eq!(library.theme(former.id()), Some(&former.theme));

    // Written, but its place is taken: the temporary file does not stay.
    let taken = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(path(taken.path(), former.id()).join("full")).unwrap();
    save(taken.path(), &former).unwrap_err();
    assert_eq!(files(taken.path()).len(), 1);
}

/// F504: whatever the damage, the theme is listed with its reason, and its
/// name if it can still be told; the others do not suffer from it.
#[test]
fn a_damaged_file_is_listed_with_its_reason() {
    let dir = tempfile::tempdir().unwrap();
    let whole = prepared("Nuit", Some("a.png"));
    save(dir.path(), &whole).unwrap();
    save(dir.path(), &prepared("Aube", None)).unwrap();
    let file = path(dir.path(), whole.id());
    let mut flipped = whole.file.clone();
    *flipped.last_mut().unwrap() ^= 1;
    let mut heavy = whole.file.clone();
    heavy.resize(3 * 1024 * 1024, 0);
    let half = &whole.file[..whole.file.len() / 2];
    for (bytes, name, fault) in [
        (flipped.as_slice(), Some("Nuit"), ThemeFault::Damaged),
        (half, Some("Nuit"), ThemeFault::Damaged),
        (&heavy, Some("Nuit"), ThemeFault::TooHeavy),
        (b"", None, ThemeFault::Damaged),
        (b"\xFF\xFE\n\n\n", None, ThemeFault::Damaged),
    ] {
        std::fs::write(&file, bytes).unwrap();
        let library = load(dir.path(), ThemeChoice::Imported(whole.id()));
        let aube = (Some("Aube"), None);
        assert_eq!(listed(&library), [aube, (name, Some(fault))]);
        assert!(library.theme(whole.id()).is_none());
        assert!(library.picture(whole.id()).is_none());
        assert_eq!(library.arrival(&whole), Arrival::Replaces);
        assert!(file.exists(), "never erased");
    }
}

/// F504: a theme a later client wrote says so; one that breaks a rule, or that
/// is under the name of another, is damaged.
#[test]
fn a_theme_of_a_later_format_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let name = ThemeName::imported("Nuit").unwrap();
    let source = theme("Nuit", None);
    let newer = source.replace("format = 1", "format = 2");
    let broken = source.replace("format = 1", "");
    save(dir.path(), &prepared("Nuit", None)).unwrap();
    let place = path(dir.path(), id("Nuit"));
    for (name, source, listed_name, fault) in [
        (&name, &newer, Some("Nuit"), ThemeFault::NewerFormat),
        (&name, &broken, Some("Nuit"), ThemeFault::Damaged),
        (
            &ThemeName::imported("Jour").unwrap(),
            &theme("Jour", None),
            None,
            ThemeFault::Damaged,
        ),
    ] {
        let (bytes, _) = file::encode(name, source.as_bytes(), None);
        std::fs::write(&place, bytes).unwrap();
        let library = load(dir.path(), ThemeChoice::System);
        assert_eq!(listed(&library), [(listed_name, Some(fault))]);
    }
    // An image without a theme that names it, and the other way round.
    for (source, picture) in [
        (theme("Nuit", None), Some(b"image" as &[u8])),
        (theme("Nuit", Some("a.png")), None),
    ] {
        let (bytes, _) = file::encode(&name, source.as_bytes(), picture);
        std::fs::write(&place, bytes).unwrap();
        let library = load(dir.path(), ThemeChoice::System);
        assert_eq!(
            listed(&library),
            [(Some("Nuit"), Some(ThemeFault::Damaged))]
        );
    }
}

/// F503, F504: 32 themes at most; one too many in the folder is listed, and is
/// never the chosen one.
#[test]
fn themes_beyond_the_limit_are_listed_but_not_read() {
    let dir = tempfile::tempdir().unwrap();
    let names: Vec<_> = (0..=MAX_IMPORTED).map(|n| format!("Nuit {n}")).collect();
    for name in &names[1..] {
        save(dir.path(), &prepared(name, None)).unwrap();
    }
    let library = load(dir.path(), ThemeChoice::System);
    assert_eq!(library.entries().len(), MAX_IMPORTED);
    assert_eq!(
        library.arrival(&prepared("Nuit 0", None)),
        Arrival::Full,
        "the 33rd"
    );
    let known = prepared("Nuit 1", Some("a.png"));
    assert_eq!(library.arrival(&known), Arrival::Replaces);

    save(dir.path(), &prepared("Nuit 0", None)).unwrap();
    for name in &names {
        let library = load(dir.path(), ThemeChoice::Imported(id(name)));
        assert_eq!(library.entries().len(), MAX_IMPORTED + 1);
        assert!(library.theme(id(name)).is_some(), "{name}, chosen");
        let extra: Vec<_> = library
            .entries()
            .iter()
            .filter(|entry| matches!(entry.content, Err(ThemeFault::TooMany)))
            .collect();
        assert_eq!(extra.len(), 1);
    }

    // Another one removed, it can be imported again.
    let mut library = load(dir.path(), ThemeChoice::System);
    let extra = library
        .entries()
        .iter()
        .find(|entry| entry.content.is_err());
    let extra = extra.unwrap().id;
    let back = names.iter().find(|name| id(name) == extra).unwrap();
    let back = prepared(back, None);
    assert_eq!(library.arrival(&back), Arrival::Full);
    let other = names.iter().find(|name| id(name) != extra).unwrap();
    library.remove(id(other));
    assert_eq!(library.arrival(&back), Arrival::Replaces);
}

/// F503: what an interruption leaves is erased; what is not a theme is left
/// alone, and does not count.
#[test]
fn leftovers_are_erased_and_other_files_left_alone() {
    let dir = tempfile::tempdir().unwrap();
    let theme = prepared("Nuit", None);
    save(dir.path(), &theme).unwrap();
    let folder = dir.path().join(FOLDER);
    let half = path(dir.path(), id("Jour")).with_extension("tmp");
    std::fs::write(&half, &theme.file[..100]).unwrap();
    for name in ["notes.txt", "mine.theme", "other.tmp"] {
        std::fs::write(folder.join(name), "mine").unwrap();
    }
    let library = load(dir.path(), ThemeChoice::System);
    assert_eq!(listed(&library), [(Some("Nuit"), None)]);
    let nuit = format!("{}.theme", theme.id().to_hex());
    let mut expected = vec![nuit.as_str(), "mine.theme", "notes.txt", "other.tmp"];
    expected.sort_unstable();
    assert_eq!(files(dir.path()), expected);
}

/// F504: a folder that is not one, or a pipe in the place of a theme, does not
/// hold the launch.
#[test]
fn a_strange_folder_does_not_prevent_the_launch() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join(FOLDER), "a file").unwrap();
    assert!(load(dir.path(), ThemeChoice::System).entries().is_empty());
    std::fs::remove_file(dir.path().join(FOLDER)).unwrap();
    let place = path(dir.path(), id("Nuit"));
    std::fs::create_dir_all(place.parent().unwrap()).unwrap();
    #[cfg(unix)]
    {
        let made = std::process::Command::new("mkfifo").arg(&place).status();
        assert!(made.unwrap().success());
    }
    #[cfg(not(unix))]
    std::fs::create_dir(&place).unwrap();
    let library = load(dir.path(), ThemeChoice::Imported(id("Nuit")));
    assert_eq!(listed(&library), [(None, Some(ThemeFault::Damaged))]);
}

/// F504: the image of a theme chosen again: gone or damaged, its file says so;
/// refused by the system, nothing is said of the theme.
#[test]
fn a_file_the_system_refuses_is_not_a_damaged_theme() {
    let dir = tempfile::tempdir().unwrap();
    let theme = prepared("Nuit", Some("a.png"));
    let read = || read_picture(dir.path(), theme.id());
    assert_eq!(read().unwrap(), Err(ThemeFault::Damaged), "gone");
    save(dir.path(), &theme).unwrap();
    let picture = read().unwrap().unwrap();
    assert!(picture.same_file(theme.picture.as_ref().unwrap()));
    let file = path(dir.path(), theme.id());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let allow = |mode| std::fs::set_permissions(&file, PermissionsExt::from_mode(mode));
        allow(0o000).unwrap();
        // Root reads everything.
        if std::fs::read(&file).is_err() {
            assert!(read().is_err(), "held");
        }
        allow(0o600).unwrap();
    }
    std::fs::write(&file, &theme.file[..100]).unwrap();
    assert_eq!(read().unwrap(), Err(ThemeFault::Damaged));
}

/// F504: a theme removed is gone, its image with it; twice is not an error.
#[test]
fn a_theme_removed_leaves_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let theme = prepared("Nuit", Some("a.png"));
    save(dir.path(), &theme).unwrap();
    forget(dir.path(), theme.id()).unwrap();
    assert!(files(dir.path()).is_empty());
    forget(dir.path(), theme.id()).unwrap();
}

/// The choice is kept as text; anything else is not an identifier.
#[test]
fn an_identifier_is_read_back_only_as_written() {
    let id = id("Nuit");
    let text = id.to_hex();
    assert_eq!(text.len(), 32);
    assert_eq!(ImportedId::from_hex(&text), Some(id));
    let upper = format!("AB{}", &text[2..]);
    for other in ["", "../nuit", &text[1..], &format!("{text}0"), &upper] {
        assert_eq!(ImportedId::from_hex(other), None, "{other}");
    }
}
