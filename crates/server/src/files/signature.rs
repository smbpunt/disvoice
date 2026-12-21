//! Signature of a received file (F249, F251, F298): its twelve first bytes
//! tell a GIF (`GIF87a`, `GIF89a`), a PNG, a JPEG or a WebP. Nothing else of
//! a received file is read, and it is never decoded. The pictures of the
//! link previews are recognized by the same rule (`link_preview::picture`),
//! then decoded and re-encoded there.

/// Number of bytes read to recognize a file.
pub(crate) const SIGNATURE_BYTES: usize = 12;

/// Shortest file that can carry the signature of a GIF.
pub(crate) const GIF_SIGNATURE_BYTES: usize = 6;

/// What the first bytes of a file say of it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Signature {
    /// A GIF.
    Gif,
    /// A PNG: `89 50 4E 47 0D 0A 1A 0A`.
    Png,
    /// A JPEG: `FF D8 FF`.
    Jpeg,
    /// A WebP: `RIFF`, four bytes, `WEBP`.
    Webp,
    /// Anything else, a file too short for its signature included.
    #[default]
    Other,
}

impl Signature {
    /// Signature of a file starting with `first`; only its twelve first
    /// bytes are looked at.
    pub(crate) fn of(first: &[u8]) -> Self {
        let first = first.get(..SIGNATURE_BYTES).unwrap_or(first);
        match first {
            [b'G', b'I', b'F', b'8', b'7' | b'9', b'a', ..] => Signature::Gif,
            [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, ..] => Signature::Png,
            [0xFF, 0xD8, 0xFF, ..] => Signature::Jpeg,
            [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P'] => Signature::Webp,
            // Any other start, a file too short for its signature included.
            [..] => Signature::Other,
        }
    }

    /// Is it a picture a profile may carry: PNG, JPEG or WebP, never a GIF
    /// (F297, F298)?
    pub(crate) fn is_profile_picture(self) -> bool {
        match self {
            Signature::Png | Signature::Jpeg | Signature::Webp => true,
            Signature::Gif | Signature::Other => false,
        }
    }
}

/// The first bytes of a file, gathered while it streams in.
#[derive(Debug, Clone, Default)]
pub(crate) struct Head {
    bytes: [u8; SIGNATURE_BYTES],
    len: usize,
}

impl Head {
    /// Keeps what is still missing of the first bytes from `chunk`.
    pub(crate) fn take(&mut self, chunk: &[u8]) {
        let missing = SIGNATURE_BYTES - self.len;
        let kept = missing.min(chunk.len());
        self.bytes[self.len..self.len + kept].copy_from_slice(&chunk[..kept]);
        self.len += kept;
    }

    /// Signature of what was gathered.
    pub(crate) fn signature(&self) -> Signature {
        Signature::of(&self.bytes[..self.len])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\x0d";
    const WEBP: &[u8] = b"RIFF\x24\0\0\0WEBPVP8 ";

    #[test]
    fn only_the_two_gif_signatures_are_gifs() {
        assert_eq!(Signature::of(b"GIF89a\x01\x02"), Signature::Gif);
        assert_eq!(Signature::of(b"GIF87a"), Signature::Gif);
        assert_eq!(Signature::of(b"GIF88a"), Signature::Other);
        assert_eq!(Signature::of(b"gif89a"), Signature::Other);
        assert_eq!(Signature::of(b"GIF89"), Signature::Other);
        assert_eq!(Signature::of(b""), Signature::Other);
    }

    #[test]
    fn png_jpeg_and_webp_are_recognized() {
        assert_eq!(Signature::of(PNG), Signature::Png);
        assert_eq!(Signature::of(&PNG[..8]), Signature::Png);
        assert_eq!(Signature::of(&PNG[..7]), Signature::Other);
        assert_eq!(Signature::of(b"\x89PNG\r\n\x1a\x0b"), Signature::Other);
        assert_eq!(Signature::of(b"\xff\xd8\xff\xe0"), Signature::Jpeg);
        assert_eq!(Signature::of(b"\xff\xd8\xff"), Signature::Jpeg);
        assert_eq!(Signature::of(b"\xff\xd8\xfe"), Signature::Other);
        assert_eq!(Signature::of(WEBP), Signature::Webp);
        assert_eq!(Signature::of(&WEBP[..11]), Signature::Other);
        assert_eq!(Signature::of(b"RIFF\x24\0\0\0WAVEfmt "), Signature::Other);
        assert_eq!(Signature::of(b"%PDF-1.7\n%\xe2\xe3"), Signature::Other);
    }

    /// The thirteenth byte and beyond are never looked at.
    #[test]
    fn only_twelve_bytes_are_read() {
        let mut long = WEBP.to_vec();
        long.extend_from_slice(b"anything after");
        assert_eq!(Signature::of(&long), Signature::Webp);
    }

    #[test]
    fn only_png_jpeg_and_webp_are_profile_pictures() {
        assert!(Signature::Png.is_profile_picture());
        assert!(Signature::Jpeg.is_profile_picture());
        assert!(Signature::Webp.is_profile_picture());
        assert!(!Signature::Gif.is_profile_picture());
        assert!(!Signature::Other.is_profile_picture());
    }

    #[test]
    fn the_head_is_gathered_across_chunks() {
        let mut head = Head::default();
        for chunk in [&b"GI"[..], b"", b"F8", b"9a and the rest"] {
            head.take(chunk);
        }
        assert_eq!(head.signature(), Signature::Gif);
        let mut short = Head::default();
        short.take(b"GIF8");
        assert_eq!(short.signature(), Signature::Other);
        let mut webp = Head::default();
        for chunk in WEBP.chunks(5) {
            webp.take(chunk);
        }
        webp.take(b"more");
        assert_eq!(webp.signature(), Signature::Webp);
    }
}
