//! Kind of a picture of a link preview (F386, F411), decided on its first
//! bytes only, as for a received file (`files::Signature`): never on the
//! announced type nor on the name. PNG, JPEG, WebP and GIF only, at least
//! twelve bytes; SVG, HTML, PDF, BMP, ICO, TIFF, AVIF and anything else are
//! refused.

use crate::files::{SIGNATURE_BYTES, Signature};

/// A kind of picture the link previews decode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PictureKind {
    /// A PNG, an APNG included (its first frame).
    Png,
    /// A JPEG.
    Jpeg,
    /// A WebP, animated or not (its first frame).
    Webp,
    /// A GIF (its first frame).
    Gif,
}

impl PictureKind {
    /// Kind of a picture starting with `first`: `None` for anything else, a
    /// file shorter than twelve bytes included.
    pub(crate) fn of(first: &[u8]) -> Option<Self> {
        if first.len() < SIGNATURE_BYTES {
            return None;
        }
        match Signature::of(first) {
            Signature::Png => Some(PictureKind::Png),
            Signature::Jpeg => Some(PictureKind::Jpeg),
            Signature::Webp => Some(PictureKind::Webp),
            Signature::Gif => Some(PictureKind::Gif),
            Signature::Other => None,
        }
    }
}

/// Do these first bytes of a response start a picture (F386)? Then the
/// response is handled as a picture, otherwise as a page; at least twelve
/// bytes are needed.
pub(crate) fn is_picture(first: &[u8]) -> bool {
    PictureKind::of(first).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR";

    /// F411: the four kinds, on their first bytes only.
    #[test]
    fn the_four_kinds_are_recognized_on_their_first_bytes() {
        assert_eq!(PictureKind::of(PNG), Some(PictureKind::Png));
        let jpeg = b"\xff\xd8\xff\xe0\0\x10JFIF\0\x01";
        assert_eq!(PictureKind::of(jpeg), Some(PictureKind::Jpeg));
        let webp = b"RIFF\x24\0\0\0WEBPVP8 ";
        assert_eq!(PictureKind::of(webp), Some(PictureKind::Webp));
        assert_eq!(
            PictureKind::of(b"GIF89a\x01\0\x01\0\0\0"),
            Some(PictureKind::Gif)
        );
        assert_eq!(
            PictureKind::of(b"GIF87a\x01\0\x01\0\0\0"),
            Some(PictureKind::Gif)
        );
    }

    /// F411: SVG, HTML, PDF, BMP, ICO, TIFF and AVIF are refused, whatever
    /// they are served as.
    #[test]
    fn other_formats_are_refused() {
        let others: [&[u8]; 8] = [
            b"<svg xmlns=\"http://www.w3.org/2000/svg\"></svg>",
            b"<?xml version=\"1.0\"?><svg></svg>",
            b"<!doctype html><html><title>x</title></html>",
            b"%PDF-1.7\n%\xe2\xe3\xcf\xd3\n1 0 obj",
            b"BM\x36\0\0\0\0\0\0\0\x36\0\0\0\x28\0",
            b"\0\0\x01\0\x01\0\x10\x10\0\0\x01\0 \0",
            b"II*\0\x08\0\0\0\0\0\0\0\0\0",
            b"\0\0\0\x1cftypavif\0\0\0\0avifmif1",
        ];
        for other in others {
            assert_eq!(PictureKind::of(other), None, "{other:?}");
            assert!(!is_picture(other));
        }
    }

    /// F411: fewer than twelve bytes are refused, even with a valid start.
    #[test]
    fn fewer_than_twelve_bytes_are_refused() {
        for len in 0..SIGNATURE_BYTES {
            assert_eq!(PictureKind::of(&PNG[..len]), None, "{len} bytes");
        }
        assert!(is_picture(&PNG[..SIGNATURE_BYTES]));
        assert!(!is_picture(b"GIF89a\x01\0"));
    }
}
