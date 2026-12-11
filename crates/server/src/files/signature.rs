//! Signature of a received file (F249, F251): its six first bytes tell a
//! GIF (`GIF87a`, `GIF89a`). Nothing else of a file is ever read, and
//! nothing is decoded.

/// Number of bytes read to recognize a GIF.
pub(crate) const SIGNATURE_BYTES: usize = 6;

/// What the first bytes of a file say of it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Signature {
    /// A GIF.
    Gif,
    /// Anything else, a file shorter than six bytes included.
    #[default]
    Other,
}

impl Signature {
    /// Signature of a file starting with `first`.
    pub(crate) fn of(first: &[u8]) -> Self {
        match first.get(..SIGNATURE_BYTES) {
            Some(b"GIF87a" | b"GIF89a") => Signature::Gif,
            Some(_) | None => Signature::Other,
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

    #[test]
    fn only_the_two_gif_signatures_are_gifs() {
        assert_eq!(Signature::of(b"GIF89a\x01\x02"), Signature::Gif);
        assert_eq!(Signature::of(b"GIF87a"), Signature::Gif);
        assert_eq!(Signature::of(b"GIF88a"), Signature::Other);
        assert_eq!(Signature::of(b"gif89a"), Signature::Other);
        assert_eq!(Signature::of(b"GIF89"), Signature::Other);
        assert_eq!(Signature::of(b"\x89PNG\r\n"), Signature::Other);
        assert_eq!(Signature::of(b""), Signature::Other);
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
    }
}
