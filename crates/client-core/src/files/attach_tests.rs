//! F239: what is sent for each kind of attached file.

use disvoice_protocol::{FileSize, ImageFormat, UploadContent};
use image::{DynamicImage, Rgb, RgbImage};

use super::*;
use crate::files::picture::tests::{gif, jpeg, png, with_exif};

fn memory(loaded: &Loaded) -> &[u8] {
    match &loaded.body {
        Body::Memory(payload) => payload.bytes(),
        Body::Disk { path, .. } => panic!("left on the disk: {}", path.display()),
    }
}

fn format(loaded: &Loaded) -> Option<ImageFormat> {
    match loaded.preview.as_ref()?.content() {
        UploadContent::Image { format, .. } => Some(format),
        UploadContent::File | UploadContent::Avatar { .. } | UploadContent::Background { .. } => {
            None
        }
    }
}

fn write(dir: &tempfile::TempDir, name: &str, bytes: &[u8]) -> PathBuf {
    let path = dir.path().join(name);
    assert!(std::fs::write(&path, bytes).is_ok());
    path
}

fn load_ok(source: Attachable) -> Loaded {
    load(source, MAX).unwrap_or_else(|error| panic!("{error}"))
}

const MAX: u64 = 10 * 1024 * 1024;

fn disk(path: PathBuf, size: u64) -> Body {
    let size = FileSize::new(size).unwrap_or_else(|error| panic!("{error}"));
    Body::Disk { path, size }
}

#[test]
fn a_gif_is_sent_byte_for_byte() {
    let original = gif();
    let pasted = load_ok(Attachable::Pasted {
        name: "a.gif".into(),
        bytes: original.clone(),
    });
    assert_eq!(memory(&pasted), original.as_slice());
    assert_eq!(pasted.body.size().get(), original.len() as u64);
    assert_eq!(format(&pasted), Some(ImageFormat::Gif));

    let dir = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
    let path = write(&dir, "a.gif", &original);
    let on_disk = load_ok(Attachable::Path(path.clone()));
    let size = original.len() as u64;
    assert_eq!(on_disk.body, disk(path, size), "the file itself is sent");
    assert_eq!(format(&on_disk), Some(ImageFormat::Gif));
}

#[test]
fn an_image_is_known_by_its_bytes_not_its_name() {
    let dir = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
    let bytes = png(&DynamicImage::ImageRgb8(RgbImage::from_pixel(
        8,
        8,
        Rgb([1, 2, 3]),
    )));
    let loaded = load_ok(Attachable::Path(write(&dir, "photo.jpg", &bytes)));
    assert_eq!(format(&loaded), Some(ImageFormat::Png));
    let text = write(&dir, "image.png", b"not an image");
    let loaded = load_ok(Attachable::Path(text.clone()));
    assert_eq!(loaded.body, disk(text, 12));
    assert_eq!(loaded.preview, None);
}

#[test]
fn a_photo_from_the_disk_is_sent_without_its_metadata() {
    let dir = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
    let photo = with_exif(&jpeg(&RgbImage::from_pixel(64, 32, Rgb([9, 9, 9]))), 6);
    let loaded = load_ok(Attachable::Path(write(&dir, "photo.jpg", &photo)));
    let sent = memory(&loaded);
    assert_eq!(loaded.body.size().get(), sent.len() as u64);
    assert!(!String::from_utf8_lossy(sent).contains("Exif"));
    let upright = image::load_from_memory(sent).map(|image| (image.width(), image.height()));
    assert_eq!(upright.ok(), Some((32, 64)));
}

#[test]
fn a_large_image_leaves_only_its_reduced_bytes() {
    let wide = DynamicImage::ImageRgb8(RgbImage::from_pixel(8000, 2, Rgb([5, 5, 5])));
    let loaded = load_ok(Attachable::Pasted {
        name: "wide.png".into(),
        bytes: png(&wide),
    });
    let sent = image::load_from_memory(memory(&loaded)).map(|image| image.width());
    assert_eq!(sent.ok(), Some(2560));
}

#[test]
fn empty_and_missing_files() {
    let dir = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
    let empty = load(Attachable::Path(write(&dir, "empty.png", b"")), MAX);
    assert!(matches!(empty, Err(LoadError::Empty)));
    let pasted = load(
        Attachable::Pasted {
            name: "e".into(),
            bytes: Vec::new(),
        },
        MAX,
    );
    assert!(matches!(pasted, Err(LoadError::Empty)));
    let missing = load(Attachable::Path(dir.path().join("missing")), MAX);
    assert!(matches!(missing, Err(LoadError::Io(_))));
}

#[test]
fn the_same_pasted_bytes_have_the_same_key() {
    let paste = |bytes: &[u8]| {
        load_ok(Attachable::Pasted {
            name: "image.png".into(),
            bytes: bytes.to_vec(),
        })
        .key
    };
    assert_eq!(paste(b"abc"), paste(b"abc"));
    assert_ne!(paste(b"abc"), paste(b"abd"));
}

#[test]
fn an_image_too_heavy_to_be_read_is_refused_not_sent_raw() {
    let dir = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
    let path = write(&dir, "huge.png", b"\x89PNG\r\n\x1a\n");
    // A sparse file: its size is announced, nothing is written.
    let file = std::fs::OpenOptions::new().write(true).open(&path);
    let grown = file.and_then(|file| file.set_len(MAX_IMAGE_READ_BYTES + 1));
    assert!(grown.is_ok());
    let loaded = load(Attachable::Path(path), MAX);
    assert!(matches!(
        loaded,
        Err(LoadError::Image(ImageRefusal::TooHeavyToRead))
    ));
}

#[test]
fn debug_shows_lengths_not_bytes() {
    let pasted = Attachable::Pasted {
        name: "a.png".into(),
        bytes: vec![0xAB; 3],
    };
    assert_eq!(
        format!("{pasted:?}"),
        r#"Pasted { name: "a.png", bytes: 3 }"#
    );
    let body = Body::Memory(Payload::new(vec![0xAB; 3]).unwrap_or_else(|error| panic!("{error}")));
    assert_eq!(format!("{body:?}"), "Memory(3 bytes)");
}

/// F251: a GIF imported takes the name of its file without the extension.
#[test]
fn an_imported_gif_is_named_after_its_file() {
    let name = |file: &str| import_name(file).map(|name| name.as_str().to_owned());
    assert_eq!(
        name("chat qui danse.gif").as_deref(),
        Some("chat qui danse")
    );
    assert_eq!(name(".gif").as_deref(), Some(".gif"));
    assert_eq!(name("a.b.gif").as_deref(), Some("a.b"));
    let long = format!("{}.gif", "x".repeat(100));
    assert_eq!(
        name(&long).map(|name| name.chars().count()),
        Some(MAX_NAME_CHARS)
    );
}
