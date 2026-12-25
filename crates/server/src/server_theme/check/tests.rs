//! Values and images an honest client never sends.

use disvoice_theme::BuiltIn;
use image::codecs::jpeg::JpegEncoder;
use image::{DynamicImage, GrayImage, RgbImage};
use sha2::Digest;

use super::*;

/// A theme one can import, naming an image or not.
fn theme(image: Image) -> String {
    let source = BuiltIn::Neon.source().replacen("\"Neon\"", "\"Braise\"", 1);
    match image {
        Image::Absent => source,
        Image::Given => source.replacen(
            "\n[[backdrop.blobs]]",
            "\n[backdrop.image]\nfile = \"fond.png\"\nveil = \"#101010 40%\"\n\n[[backdrop.blobs]]",
            1,
        ),
    }
}

fn values(text: &str) -> ThemeValues {
    ThemeValues::new(text).unwrap()
}

#[test]
fn values_and_image_go_together() {
    for named in [Image::Given, Image::Absent] {
        for given in [Image::Given, Image::Absent] {
            let text = values(&theme(named));
            let checked = check_values(text.clone(), given);
            if named == given {
                assert_eq!(checked.unwrap().text(), &text);
            } else {
                assert_eq!(checked, Err(InvalidTheme), "{named:?}, {given:?}");
            }
        }
    }
}

/// F507: whatever `disvoice-theme` refuses is refused, with or without an
/// image; its own tests say what that is.
#[test]
fn values_that_are_no_theme_are_refused() {
    let good = theme(Image::Absent);
    let without_field = good.replacen("field = \"#1B1C22\"\n", "", 1);
    assert_ne!(without_field, good);
    for text in [
        "a".to_owned(),
        "a".repeat(16_384),
        "[".repeat(16_384),
        "format = 1".to_owned(),
        without_field,
        good.replacen("format = 1", "format = 2", 1),
        good.replacen("format = 1", "format = 0", 1),
        good.replacen("format = 1", "format = 1\nscript = \"x\"", 1),
        good.replacen("\"Braise\"", "\"Neon\"", 1),
        good.replacen("#0E0F13", "url(http://x)", 1),
    ] {
        for image in [Image::Given, Image::Absent] {
            let refused = check_values(values(&text), image);
            assert_eq!(refused, Err(InvalidTheme), "{text:.60}");
        }
    }
}

fn png(width: u32, height: u32) -> Vec<u8> {
    let mut bytes = Cursor::new(Vec::new());
    let image = DynamicImage::ImageRgb8(RgbImage::new(width, height));
    image.write_to(&mut bytes, ImageFormat::Png).unwrap();
    bytes.into_inner()
}

fn jpeg(width: u32, height: u32) -> Vec<u8> {
    let mut bytes = Vec::new();
    let image = GrayImage::new(width, height);
    JpegEncoder::new(&mut bytes).encode_image(&image).unwrap();
    bytes
}

/// Is `bytes` accepted as an image of this format and of these sides?
fn accepted(bytes: &[u8], format: BackgroundFormat, (width, height): (u64, u64)) -> bool {
    let announced = AnnouncedImage {
        upload: UploadId::new(4).unwrap(),
        content: BlobHash::finish(sha2::Sha256::new()),
        format,
        dimensions: BackgroundDimensions::new(width, height).unwrap(),
    };
    let checked = check_image(announced.clone(), bytes);
    if let Some(image) = &checked {
        assert_eq!(
            (image.upload, &image.content),
            (announced.upload, &announced.content)
        );
    }
    checked.is_some()
}

#[test]
fn an_image_is_what_was_announced() {
    use BackgroundFormat::{Jpeg, Png};
    assert!(accepted(&png(40, 30), Png, (40, 30)));
    assert!(accepted(&jpeg(40, 30), Jpeg, (40, 30)));
    assert!(accepted(&png(2_560, 1_440), Png, (2_560, 1_440)));
    // Sides swapped, one off, or another image altogether.
    for sides in [(30, 40), (40, 31), (39, 30), (1, 1), (2_560, 1_440)] {
        assert!(!accepted(&png(40, 30), Png, sides), "{sides:?}");
        assert!(!accepted(&jpeg(40, 30), Jpeg, sides), "{sides:?}");
    }
    // The other format, with the right sides.
    assert!(!accepted(&png(40, 30), Jpeg, (40, 30)));
    assert!(!accepted(&jpeg(40, 30), Png, (40, 30)));
}

#[test]
fn a_header_that_cannot_be_read_is_no_image() {
    use BackgroundFormat::{Jpeg, Png};
    let (png, jpeg) = (png(40, 30), jpeg(40, 30));
    let sides = (40, 30);
    for bytes in [&b""[..], b"GIF89a", b"RIFF\x24\0\0\0WEBPVP8 ", b"<svg/>"] {
        assert!(!accepted(bytes, Png, sides) && !accepted(bytes, Jpeg, sides));
    }
    // Right first bytes, then nothing, or anything.
    assert!(!accepted(&png[..8], Png, sides));
    assert!(!accepted(&png[..24], Png, sides));
    assert!(!accepted(&jpeg[..4], Jpeg, sides));
    let filler = [0xA5; 4_096];
    assert!(!accepted(&[&png[..8], &filler].concat(), Png, sides));
    assert!(!accepted(&[&jpeg[..3], &filler].concat(), Jpeg, sides));
    // The sides alone rewritten in the header: its checksum tells.
    let mut forged = png.clone();
    forged[19] = 41;
    assert!(!accepted(&forged, Png, (41, 30)));
}

/// Whatever is cut or flipped, the check ends without a panic.
#[test]
fn damaged_images_never_panic() {
    for (bytes, format) in [
        (png(40, 30), BackgroundFormat::Png),
        (jpeg(40, 30), BackgroundFormat::Jpeg),
    ] {
        for at in 0..bytes.len() {
            accepted(&bytes[..at], format, (40, 30));
            for value in [0x00, 0xFF, bytes[at] ^ 0x81] {
                let mut damaged = bytes.clone();
                damaged[at] = value;
                accepted(&damaged, format, (40, 30));
            }
        }
    }
}
