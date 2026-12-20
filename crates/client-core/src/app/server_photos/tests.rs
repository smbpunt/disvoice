//! The pictures of the servers kept, fetched and forgotten (F363, F364),
//! then written and read back from the disk.

use std::collections::HashMap;
use std::sync::Arc;

use disvoice_protocol::AvatarId;

use super::{DiskChange, Kept, Served, ServerPhotoChange, ServerPhotos, disk};
use crate::address::ServerAddress;
use crate::servers::ServerId;

const SERVER: ServerId = ServerId(1);

fn address(host: &str) -> ServerAddress {
    host.parse().unwrap()
}

fn avatar(id: &str) -> AvatarId {
    AvatarId::new(id).unwrap()
}

fn served<'a>(at: &'a ServerAddress, photo: Option<&'a AvatarId>) -> Served<'a> {
    Served {
        server: SERVER,
        address: at,
        photo,
        open: true,
    }
}

fn kept(id: &str, bytes: &[u8]) -> Kept {
    Kept {
        avatar: avatar(id),
        bytes: Arc::from(bytes),
    }
}

/// F363: a connected server's picture is fetched once, kept and written
/// when it arrives; asked again, nothing more happens.
#[test]
fn a_new_picture_is_fetched_once_then_kept_and_written() {
    let at = address("one.example.org");
    let p1 = avatar("p1");
    let mut photos = ServerPhotos::default();
    let first = photos.settle(&[served(&at, Some(&p1))], true);
    assert_eq!(first, [ServerPhotoChange::Fetch(SERVER, p1.clone())]);
    assert!(photos.settle(&[served(&at, Some(&p1))], true).is_empty());

    let written = photos.arrived((SERVER, &at), &p1, Arc::from(&b"png"[..]));
    assert_eq!(
        written,
        [ServerPhotoChange::Disk(DiskChange::Save(
            at.clone(),
            kept("p1", b"png")
        ))]
    );
    assert_eq!(photos.kept(&at), Some(&kept("p1", b"png")));
    assert!(photos.settle(&[served(&at, Some(&p1))], true).is_empty());
}

/// F364: pictures hidden, nothing is fetched; a fetch on its way stops.
#[test]
fn nothing_is_fetched_while_the_pictures_are_hidden() {
    let at = address("one.example.org");
    let p1 = avatar("p1");
    let mut photos = ServerPhotos::default();
    assert!(photos.settle(&[served(&at, Some(&p1))], false).is_empty());
    photos.settle(&[served(&at, Some(&p1))], true);
    let hidden = photos.settle(&[served(&at, Some(&p1))], false);
    assert_eq!(hidden, [ServerPhotoChange::Cancel(SERVER, p1.clone())]);
    assert!(!photos.awaits(SERVER, &p1));
}

/// F363: the server says another picture, or none: the kept one leaves
/// memory and disk; the new one is fetched.
#[test]
fn a_changed_or_removed_picture_erases_the_kept_one() {
    let at = address("one.example.org");
    let (p1, p2) = (avatar("p1"), avatar("p2"));
    let loaded = HashMap::from([(at.clone(), kept("p1", b"one"))]);
    let mut photos = ServerPhotos::loaded(loaded.clone());
    let changed = photos.settle(&[served(&at, Some(&p2))], true);
    assert_eq!(
        changed,
        [
            ServerPhotoChange::Disk(DiskChange::Forget(at.clone())),
            ServerPhotoChange::Fetch(SERVER, p2.clone()),
        ]
    );
    assert_eq!(photos.kept(&at), None);

    let mut photos = ServerPhotos::loaded(loaded);
    let removed = photos.settle(&[served(&at, None)], true);
    assert_eq!(
        removed,
        [ServerPhotoChange::Disk(DiskChange::Forget(at.clone()))]
    );
    // Not connected: the kept picture stays as it is.
    let mut photos = ServerPhotos::loaded(HashMap::from([(at.clone(), kept("p1", b"one"))]));
    assert!(photos.settle(&[], true).is_empty());
    assert_eq!(photos.kept(&at), Some(&kept("p1", b"one")));
    // Connected, the same picture: nothing to do.
    assert!(photos.settle(&[served(&at, Some(&p1))], true).is_empty());
}

/// A fetch waits for the file session; one that failed is not asked
/// again before the next session.
#[test]
fn a_failed_fetch_waits_for_the_next_session() {
    let at = address("one.example.org");
    let p1 = avatar("p1");
    let mut photos = ServerPhotos::default();
    let closed = Served {
        open: false,
        ..served(&at, Some(&p1))
    };
    assert!(photos.settle(&[closed], true).is_empty());
    photos.settle(&[served(&at, Some(&p1))], true);
    photos.failed(SERVER, &p1);
    assert!(photos.settle(&[served(&at, Some(&p1))], true).is_empty());
    photos.session_began(SERVER);
    let again = photos.settle(&[served(&at, Some(&p1))], true);
    assert_eq!(again, [ServerPhotoChange::Fetch(SERVER, p1)]);
}

/// F363: a server forgotten loses its picture, its fetch and its file.
#[test]
fn a_forgotten_server_loses_its_picture() {
    let at = address("one.example.org");
    let p2 = avatar("p2");
    let mut photos = ServerPhotos::loaded(HashMap::from([(at.clone(), kept("p1", b"one"))]));
    photos.settle(&[served(&at, Some(&p2))], true);
    let forgotten = photos.forget(SERVER, &at);
    assert_eq!(
        forgotten,
        [
            ServerPhotoChange::Cancel(SERVER, p2),
            ServerPhotoChange::Disk(DiskChange::Forget(at.clone())),
        ]
    );
    assert_eq!(photos.kept(&at), None);
}

/// A PNG a tile can show.
fn png() -> Vec<u8> {
    let mut out = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgb8(image::RgbImage::new(8, 8))
        .write_to(&mut out, image::ImageFormat::Png)
        .unwrap();
    out.into_inner()
}

/// F363: written, read back at launch for a listed server, whatever the
/// length of its host; the file of a server no longer listed is erased.
#[test]
fn the_pictures_are_read_back_from_the_disk() {
    let dir = tempfile::tempdir().unwrap();
    let long = format!("{}.example.org:9000", "h".repeat(60));
    let (one, two, far) = (
        address("one.example.org"),
        address("two.example.org:9000"),
        address(&long),
    );
    for at in [&one, &two, &far] {
        disk::save(dir.path(), at, &kept("p1", &png())).unwrap();
    }
    let loaded = disk::load(dir.path(), &[one.clone(), far.clone()]);
    let expected = HashMap::from([
        (one.clone(), kept("p1", &png())),
        (far.clone(), kept("p1", &png())),
    ]);
    assert_eq!(loaded, expected);
    assert!(!disk::path(dir.path(), &two).exists());

    disk::forget(dir.path(), &one).unwrap();
    disk::forget(dir.path(), &one).unwrap();
    assert!(!disk::load(dir.path(), &[one]).contains_key(&address("one.example.org")));
}

/// F363: at launch, a damaged file, bytes a tile cannot show, a leftover
/// `.tmp` and a file of another name are erased: the picture is fetched
/// again at connection.
#[test]
fn damaged_and_stray_files_are_erased_at_launch() {
    let dir = tempfile::tempdir().unwrap();
    let (one, two) = (address("one.example.org"), address("two.example.org"));
    disk::save(dir.path(), &one, &kept("p1", b"not a picture")).unwrap();
    let damaged = disk::path(dir.path(), &two);
    std::fs::write(&damaged, b"no line feed").unwrap();
    let folder = dir.path().join(disk::FOLDER);
    let stray = [folder.join("left.tmp"), folder.join("other.photo")];
    for file in &stray {
        std::fs::write(file, b"x").unwrap();
    }
    assert!(disk::load(dir.path(), &[one.clone(), two]).is_empty());
    assert!(!disk::path(dir.path(), &one).exists() && !damaged.exists());
    assert!(stray.iter().all(|file| !file.exists()));
}
