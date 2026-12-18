//! Thumbnail of a GIF of the drop folder (F274): drawn from its first
//! frame (`preview`), decoded on a blocking thread while streaming from the
//! file; when that fails, the fixed grey square and its dimensions, with
//! the reason, for the line logged once the GIF is imported. The
//! decodings are counted, so that a test can tell that a GIF kept out was
//! not decoded again.

use std::borrow::Cow;
use std::io;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use disvoice_protocol::PixelSize;
use sha2::{Digest, Sha256};

use super::import::open;
use super::preview::{Preview, Unusable, preview};
use crate::files::{BlobHash, BlobStore, BlobWriter, DiskBlobs};

/// A grey PNG square of `SIDE` pixels.
const PLACEHOLDER: &[u8] = include_bytes!("placeholder.png");

/// Side of the square, in pixels: the dimensions announced for a GIF that
/// keeps it.
const SIDE: u64 = 240;

/// A thumbnail, with its content hash and the dimensions of its GIF.
#[derive(Debug, Clone)]
pub(crate) struct Thumbnail {
    bytes: Cow<'static, [u8]>,
    /// Content of the thumbnail.
    pub(crate) hash: BlobHash,
    /// Announced width of the GIF.
    pub(crate) width: PixelSize,
    /// Announced height of the GIF.
    pub(crate) height: PixelSize,
}

fn hash(bytes: &[u8]) -> BlobHash {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    BlobHash::finish(hasher)
}

impl Thumbnail {
    /// The grey square; `None` never happens: its side is valid.
    pub(crate) fn placeholder() -> Option<Self> {
        let side = PixelSize::new(SIDE).ok()?;
        Some(Self {
            bytes: Cow::Borrowed(PLACEHOLDER),
            hash: hash(PLACEHOLDER),
            width: side,
            height: side,
        })
    }

    fn drawn(preview: Preview) -> Self {
        Self {
            hash: hash(&preview.bytes),
            bytes: Cow::Owned(preview.bytes),
            width: preview.width,
            height: preview.height,
        }
    }

    /// Its size, in bytes.
    pub(crate) fn size(&self) -> u64 {
        self.bytes.len() as u64
    }

    /// Writes it in a new content of `blobs`, not yet committed.
    pub(crate) async fn write(
        &self,
        blobs: &DiskBlobs,
    ) -> io::Result<<DiskBlobs as BlobStore>::Writer> {
        let mut writer = blobs.create().await?;
        writer.write(&self.bytes).await?;
        Ok(writer)
    }
}

/// Draws thumbnails, the grey square at hand, counting its decodings.
#[derive(Debug)]
pub(crate) struct Drawer {
    placeholder: Thumbnail,
    decodings: Arc<AtomicU64>,
}

impl Drawer {
    /// A drawer counting in `decodings`; `None` never happens (see
    /// `Thumbnail::placeholder`).
    pub(crate) fn new(decodings: Arc<AtomicU64>) -> Option<Self> {
        Some(Self {
            placeholder: Thumbnail::placeholder()?,
            decodings,
        })
    }

    /// The thumbnail of the GIF at `path`, drawn from its first frame, or
    /// the grey square and the reason why not.
    pub(crate) async fn draw(&self, path: &Path) -> (Thumbnail, Option<Unusable>) {
        self.decodings.fetch_add(1, Ordering::Relaxed);
        let drawn = match open(path).await {
            Ok(file) => {
                let file = file.into_std().await;
                let decode = move || preview(file).map(Thumbnail::drawn);
                match tokio::task::spawn_blocking(decode).await {
                    Ok(drawn) => drawn,
                    Err(error) => Err(Unusable::Unreadable(error.to_string())),
                }
            }
            Err(error) => Err(Unusable::Unreadable(error.to_string())),
        };
        match drawn {
            Ok(thumbnail) => (thumbnail, None),
            Err(unusable) => (self.placeholder.clone(), Some(unusable)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The announced side is that of the PNG (bytes 16 to 23 of its header):
    /// a client reserves the right place.
    #[test]
    fn the_placeholder_is_a_png_of_its_announced_side() {
        assert_eq!(&PLACEHOLDER[..8], b"\x89PNG\r\n\x1a\n");
        let side = |at: usize| {
            let bytes = [
                PLACEHOLDER[at],
                PLACEHOLDER[at + 1],
                PLACEHOLDER[at + 2],
                PLACEHOLDER[at + 3],
            ];
            u32::from_be_bytes(bytes)
        };
        assert_eq!((side(16), side(20)), (SIDE as u32, SIDE as u32));
        let placeholder = Thumbnail::placeholder().unwrap();
        assert!(placeholder.size() <= disvoice_protocol::MAX_THUMBNAIL_BYTES);
        assert_eq!(
            (placeholder.width.get(), placeholder.height.get()),
            (SIDE, SIDE)
        );
    }
}
