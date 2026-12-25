//! The copies of the servers' themes (F507, F509): what is accepted from a
//! server, and from the disk.

use std::collections::HashMap;
use std::path::Path;

use disvoice_protocol::{BackgroundDimensions, BackgroundFormat, ServerTheme, ThemeBackground};
use image::RgbImage;

use super::file::sealed;
use super::samples::{SIDES, announced, given, invisible, lying_jpeg, plain_png, theme, theme_id};
use super::server::disk::{DiskChange, FOLDER, ImageLost, apply, load, path, read_picture};
use super::server::image::{ImageFault, check};
use super::server::{CopyImage, Invalid, ServerCopy};
use crate::address::ServerAddress;
use crate::app::backdrop::BackdropPicture;
use crate::files::picture::tests::jpeg;

fn address(host: &str) -> ServerAddress {
    ServerAddress::new(host, 7_000).unwrap()
}

fn picture(bytes: &[u8]) -> BackdropPicture {
    BackdropPicture::new(bytes.into())
}

fn png() -> Vec<u8> {
    plain_png(SIDES.0, SIDES.1, [10, 20, 30])
}

/// The copy of the theme `seed` with its image, and that image.
fn whole(seed: u8) -> (ServerCopy, BackdropPicture) {
    let bytes = png();
    let mut copy = ServerCopy::checked(given(seed, Some(&bytes))).unwrap();
    copy.image = CopyImage::Kept(announced(&bytes, BackgroundFormat::Png));
    (copy, picture(&bytes))
}

fn save(dir: &Path, at: &ServerAddress, copy: &ServerCopy, picture: Option<&BackdropPicture>) {
    let change = DiskChange::Save(at.clone(), copy.clone(), picture.cloned());
    apply(dir, &change).unwrap();
}

fn files(dir: &Path) -> usize {
    std::fs::read_dir(dir.join(FOLDER)).unwrap().count()
}

/// F507: the values go through the code of any theme file, and name an image
/// if and only if one is announced.
#[test]
fn a_theme_of_a_server_is_checked_again() {
    let bytes = png();
    let good = ServerCopy::checked(given(1, None)).unwrap();
    assert_eq!((good.id(), good.image), (theme_id(1), CopyImage::None));
    let pictured = ServerCopy::checked(given(1, Some(&bytes))).unwrap();
    let background = announced(&bytes, BackgroundFormat::Png);
    assert_eq!(pictured.image, CopyImage::Missing(background));
    assert!(ServerCopy::checked(invisible(1, None)).is_ok(), "allowed");

    let values = |text: String| ServerTheme {
        values: disvoice_protocol::ThemeValues::new(text).unwrap(),
        ..given(1, None)
    };
    for text in [
        "pas un thème".to_owned(),
        theme("Nuit", None).replace("format = 1", "format = 99"),
        theme("Nuit", None) + "\n[surprise]\nx = 1\n",
    ] {
        let refused = ServerCopy::checked(values(text.clone()));
        assert!(matches!(refused, Err(Invalid::Values(_))), "{text}");
    }
    let unannounced = ServerTheme {
        background: None,
        ..given(1, Some(&bytes))
    };
    let unnamed = ServerTheme {
        background: Some(background),
        ..given(1, None)
    };
    for theme in [unannounced, unnamed] {
        assert_eq!(ServerCopy::checked(theme), Err(Invalid::Background));
    }
}

/// F507: an image is the one announced, by its weight, its format and its
/// sides, and it is whole.
#[test]
fn an_image_is_the_announced_one() {
    let small = png();
    let photo = jpeg(&RgbImage::from_fn(SIDES.0, SIDES.1, |x, y| {
        image::Rgb([
            (x * 37 % 256) as u8,
            (y * 91 % 256) as u8,
            (x * y % 256) as u8,
        ])
    }));
    for (bytes, format) in [
        (&small, BackgroundFormat::Png),
        (&photo, BackgroundFormat::Jpeg),
    ] {
        let whole = announced(bytes, format);
        assert!(check(&picture(bytes), &whole).is_ok(), "{format:?}");

        let other = match format {
            BackgroundFormat::Png => BackgroundFormat::Jpeg,
            BackgroundFormat::Jpeg => BackgroundFormat::Png,
        };
        let refused = check(&picture(bytes), &announced(bytes, other));
        assert!(matches!(refused, Err(ImageFault::Format)), "{format:?}");

        let longer = [bytes.as_slice(), &[0]].concat();
        let refused = check(&picture(&longer), &whole);
        assert!(matches!(refused, Err(ImageFault::Weight)), "{format:?}");

        let sides = ThemeBackground {
            dimensions: BackgroundDimensions::new(SIDES.1.into(), SIDES.0.into()).unwrap(),
            ..whole
        };
        let refused = check(&picture(bytes), &sides);
        assert!(matches!(refused, Err(ImageFault::Sides)), "{format:?}");

        for kept in [
            20,
            bytes.len() / 2,
            bytes.len() * 3 / 4,
            bytes.len() * 9 / 10,
        ] {
            let cut = &bytes[..kept];
            let refused = check(&picture(cut), &announced(cut, format));
            assert!(refused.is_err(), "{format:?} cut at {kept}/{}", bytes.len());
        }
    }
}

/// F507: a header that lies about its sides is refused before a pixel is
/// decoded, however large they are.
#[test]
fn a_huge_image_is_refused_on_its_header() {
    for (width, height) in [(65_000, 65_000), (2_561, 1), (2_560, 1_441)] {
        let bytes = lying_jpeg(width, height);
        let refused = check(&picture(&bytes), &announced(&bytes, BackgroundFormat::Jpeg));
        assert!(
            matches!(refused, Err(ImageFault::Unreadable(_))),
            "{width} × {height}: {refused:?}"
        );
    }
    let bytes = lying_jpeg(64, 64);
    let refused = check(&picture(&bytes), &announced(&bytes, BackgroundFormat::Jpeg));
    assert!(matches!(refused, Err(ImageFault::Sides)));
}

/// F509: copies read back as they were, without their images, that come from
/// the disk on demand.
#[test]
fn the_copies_are_read_back() {
    let dir = tempfile::tempdir().unwrap();
    let (un, deux, trois) = (address("un.test"), address("deux.test"), address("::1"));
    assert!(load(dir.path(), std::slice::from_ref(&un)).is_empty());
    let (kept, image) = whole(1);
    let bare = ServerCopy::checked(given(2, None)).unwrap();
    let mut refused = ServerCopy::checked(given(3, Some(&png()))).unwrap();
    refused.image = CopyImage::Refused;
    save(dir.path(), &un, &kept, Some(&image));
    save(dir.path(), &deux, &bare, None);
    save(dir.path(), &trois, &refused, None);
    let listed = [un.clone(), deux.clone(), trois.clone()];
    let expected = HashMap::from([
        (un.clone(), kept),
        (deux.clone(), bare),
        (trois.clone(), refused),
    ]);
    assert_eq!(load(dir.path(), &listed), expected);
    let again = read_picture(dir.path(), &un, theme_id(1)).unwrap().unwrap();
    assert!(again.same_file(&image));
    for (at, id) in [(&un, 2), (&deux, 2), (&trois, 3)] {
        let lost = read_picture(dir.path(), at, theme_id(id)).unwrap();
        assert_eq!(lost, Err(ImageLost), "{at}");
    }
}

/// F509: two servers under the same identifier have each their copy; a server
/// out of the list leaves nothing, forgotten or found at launch.
#[test]
fn each_server_has_its_own_copy() {
    let dir = tempfile::tempdir().unwrap();
    let (un, deux) = (address("un.test"), address("deux.test"));
    let (kept, image) = whole(1);
    save(dir.path(), &un, &kept, Some(&image));
    save(dir.path(), &deux, &kept, Some(&image));
    assert_eq!(files(dir.path()), 2);
    for _ in 0..2 {
        apply(dir.path(), &DiskChange::Forget(un.clone())).unwrap();
        assert!(!path(dir.path(), &un).exists());
        assert!(path(dir.path(), &deux).exists());
    }
    assert!(load(dir.path(), &[un]).is_empty());
    assert_eq!(files(dir.path()), 0);
}

/// F507, F509: whatever is wrong with a file, its copy is gone, and asked
/// again; its image is checked again, even behind a right digest.
#[test]
fn a_file_that_is_not_a_valid_copy_is_erased() {
    let dir = tempfile::tempdir().unwrap();
    let at = address("un.test");
    let file = path(dir.path(), &at);
    let (kept, image) = whole(1);
    save(dir.path(), &at, &kept, Some(&image));
    let good = std::fs::read(&file).unwrap();
    let rest = &good[65..];
    let forged = |from: &[u8], to: &[u8]| {
        let place = rest.windows(from.len()).position(|part| part == from);
        let place = place.expect("something to forge");
        let forged = [&rest[..place], to, &rest[place + from.len()..]].concat();
        sealed(&forged).0
    };
    let mut flipped = good.clone();
    *flipped.last_mut().unwrap() ^= 1;
    let other = plain_png(SIDES.1, SIDES.0, [10, 20, 30]);
    let spoiled: Vec<(&str, Vec<u8>)> = vec![
        ("empty", Vec::new()),
        ("flipped", flipped),
        ("cut", good[..good.len() / 2].to_vec()),
        ("heavy", [good.clone(), vec![0; 2 << 20]].concat()),
        ("values", forged(b"[colors]", b"[coulor]")),
        ("address", forged(b"un.test", b"de.test")),
        ("format", forged(b"\"png\"", b"\"jpeg\"")),
        ("width", forged(b"\"width\":64", b"\"width\":65")),
        ("image", forged(image.bytes(), &other)),
        ("no image", forged(image.bytes(), b"")),
        ("state", forged(b"\"kept\"", b"\"missing\"")),
    ];
    for (what, bytes) in spoiled {
        std::fs::write(&file, bytes).unwrap();
        let read = read_picture(dir.path(), &at, theme_id(1)).unwrap();
        assert_eq!(read, Err(ImageLost), "{what}");
        assert!(load(dir.path(), std::slice::from_ref(&at)).is_empty());
        assert!(!file.exists(), "{what}");
    }

    // The copy of another server, under the name of this one.
    save(dir.path(), &address("deux.test"), &kept, Some(&image));
    std::fs::rename(path(dir.path(), &address("deux.test")), &file).unwrap();
    let read = read_picture(dir.path(), &at, theme_id(1)).unwrap();
    assert_eq!(read, Err(ImageLost));
    assert!(load(dir.path(), &[at, address("deux.test")]).is_empty());
    assert_eq!(files(dir.path()), 0);
}

/// F509: a link in the folder is not followed, and goes; what it points at
/// stays.
#[cfg(unix)]
#[test]
fn a_link_is_not_followed() {
    let (dir, elsewhere) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let at = address("un.test");
    let (kept, image) = whole(1);
    save(elsewhere.path(), &at, &kept, Some(&image));
    let target = path(elsewhere.path(), &at);
    std::fs::create_dir_all(dir.path().join(FOLDER)).unwrap();
    std::os::unix::fs::symlink(&target, path(dir.path(), &at)).unwrap();
    assert!(load(dir.path(), &[at]).is_empty());
    assert_eq!(files(dir.path()), 0);
    assert!(target.exists());
}

/// F509: a disk that refuses leaves the former copy whole, and what it left of
/// the new one goes at the next launch.
#[test]
fn a_refused_writing_keeps_the_former_copy() {
    let dir = tempfile::tempdir().unwrap();
    let at = address("un.test");
    let (kept, image) = whole(1);
    save(dir.path(), &at, &kept, Some(&image));
    let blocked = path(dir.path(), &at).with_extension("tmp");
    std::fs::create_dir(&blocked).unwrap();
    let (new, _) = whole(2);
    let change = DiskChange::Save(at.clone(), new, Some(image));
    apply(dir.path(), &change).unwrap_err();
    std::fs::remove_dir(&blocked).unwrap();
    std::fs::write(&blocked, b"half").unwrap();
    let copies = load(dir.path(), std::slice::from_ref(&at));
    assert_eq!(copies.get(&at), Some(&kept));
    assert_eq!(files(dir.path()), 1);
}
