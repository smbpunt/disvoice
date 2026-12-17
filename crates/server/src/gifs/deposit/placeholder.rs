//! Thumbnail of a GIF of the drop folder (F274): the server never decodes
//! an image, so it cannot draw the first image of the GIF as a client does.
//! Every GIF of the folder gets this fixed grey square, and its dimensions.

use std::io;

use disvoice_protocol::PixelSize;
use sha2::{Digest, Sha256};

use crate::files::{BlobHash, BlobStore, BlobWriter, DiskBlobs};

/// A grey PNG square of `SIDE` pixels.
const BYTES: &[u8] = include_bytes!("placeholder.png");

/// Side of the square, in pixels: the dimensions announced for the GIF.
const SIDE: u64 = 240;

/// The fixed thumbnail, with its content hash.
#[derive(Debug, Clone)]
pub(crate) struct Placeholder {
    /// Content of the thumbnail.
    pub(crate) hash: BlobHash,
    /// Announced side of the GIF.
    pub(crate) side: PixelSize,
}

impl Placeholder {
    /// The thumbnail; `None` never happens: its side is valid.
    pub(crate) fn new() -> Option<Self> {
        let mut hasher = Sha256::new();
        hasher.update(BYTES);
        Some(Self {
            hash: BlobHash::finish(hasher),
            side: PixelSize::new(SIDE).ok()?,
        })
    }

    /// Its size, in bytes.
    pub(crate) fn size(&self) -> u64 {
        BYTES.len() as u64
    }

    /// Writes it in a new content of `blobs`, not yet committed.
    pub(crate) async fn write(
        &self,
        blobs: &DiskBlobs,
    ) -> io::Result<<DiskBlobs as BlobStore>::Writer> {
        let mut writer = blobs.create().await?;
        writer.write(BYTES).await?;
        Ok(writer)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The announced side is that of the PNG (bytes 16 to 23 of its header):
    /// a client reserves the right place.
    #[test]
    fn the_placeholder_is_a_png_of_its_announced_side() {
        assert_eq!(&BYTES[..8], b"\x89PNG\r\n\x1a\n");
        let side = |at: usize| {
            u32::from_be_bytes([BYTES[at], BYTES[at + 1], BYTES[at + 2], BYTES[at + 3]])
        };
        assert_eq!((side(16), side(20)), (SIDE as u32, SIDE as u32));
        assert!(Placeholder::new().unwrap().size() <= disvoice_protocol::MAX_THUMBNAIL_BYTES);
    }
}
