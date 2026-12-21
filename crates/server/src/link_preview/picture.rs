//! Pictures of the link previews (F386, F388, F411 to F414): a downloaded
//! file in, a thumbnail and, for a direct link to an image, a displayed
//! picture out, re-encoded by the server. Its original bytes are never
//! kept nor served.
//!
//! - The kind is decided on the first bytes (`signature`): PNG, JPEG, WebP
//!   or GIF, nothing else.
//! - The sides and the decoded size are read in the header and bounded
//!   before any pixel is decoded (`decode`, `gif_frame`); a JPEG must reach
//!   its end marker (`jpeg_end`), the chunks of a WebP must lie within it
//!   (`webp_chunks`).
//! - The pixels are oriented as the EXIF says, reduced and re-encoded in
//!   JPEG, or PNG with transparency, within the sizes of F388 (`encode`):
//!   no metadata goes through. An animated picture gives its first frame.
//! - One decoding at a time, on a blocking thread; a panic is an ordinary
//!   failure; the downloaded file is erased whatever happens (`worker`).

mod decode;
pub(crate) mod encode;
pub(crate) mod gif_frame;
mod jpeg_end;
mod signature;
#[cfg(test)]
mod test_pictures;
#[cfg(test)]
mod tests;
mod webp_chunks;
mod worker;

use disvoice_protocol::PreviewPixels;

// Called by the pipeline of a preview (T146).
#[allow(unused_imports)]
pub(crate) use signature::is_picture;
#[allow(unused_imports)]
pub(crate) use worker::{Download, Pictures};

use decode::{MAX_DECODED_BYTES, MAX_PIXELS, MAX_SIDE};

/// Most bytes of the displayed picture of a direct link (F388): 1 MiB.
pub(crate) const MAX_PICTURE_BYTES: u64 = 1024 * 1024;

/// What a picture is wanted for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Usage {
    /// The thumbnail of a page or video card.
    Card,
    /// A direct link to an image: a thumbnail and a displayed picture.
    DirectLink,
}

/// Format of a re-encoded picture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PictureFormat {
    /// Opaque pictures.
    Jpeg,
    /// Pictures with transparent pixels.
    Png,
}

/// A re-encoded picture, within its sides and size.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Encoded {
    /// The encoded bytes.
    pub(crate) bytes: Vec<u8>,
    /// Width, in pixels.
    pub(crate) width: PreviewPixels,
    /// Height, in pixels.
    pub(crate) height: PreviewPixels,
    /// JPEG or PNG.
    pub(crate) format: PictureFormat,
}

impl std::fmt::Debug for Encoded {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let (width, height) = (self.width.get(), self.height.get());
        let (format, bytes) = (self.format, self.bytes.len());
        write!(f, "Encoded({format:?} {width}×{height}, {bytes} bytes)")
    }
}

/// The pictures drawn from a downloaded file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Output {
    /// The thumbnail of a card: 400 × 400 pixels and 256 KiB at most.
    Card(Encoded),
    /// A direct link to an image.
    DirectLink {
        /// 400 × 400 pixels and 256 KiB at most.
        thumbnail: Encoded,
        /// 1,600 × 1,600 pixels and 1 MiB at most.
        picture: Encoded,
    },
}

/// Why a file gives no picture. Never told to a member (F424); logged
/// without any byte of the file nor any text of a library.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub(crate) enum PictureError {
    /// Its first bytes are not those of a PNG, JPEG, WebP or GIF.
    #[error("not a PNG, JPEG, WebP or GIF")]
    NotAPicture,
    /// Its sides are zero or above the bounds.
    #[error("{width}×{height} px, not decoded (at most {MAX_SIDE} px a side and {MAX_PIXELS} px)")]
    Dimensions {
        /// Announced width.
        width: u32,
        /// Announced height.
        height: u32,
    },
    /// Its pixels would take these many bytes once decoded.
    #[error("{0} bytes once decoded, not decoded (at most {MAX_DECODED_BYTES})")]
    Memory(u64),
    /// Its decoder would allocate more than allowed (metadata, own
    /// buffers).
    #[error("above what the decoder may allocate")]
    TooLarge,
    /// It is corrupt or cut short.
    #[error("corrupt or truncated")]
    Unreadable,
    /// No re-encoding fits in the sizes.
    #[error("no re-encoding fits")]
    Unencodable,
    /// The decoder panicked.
    #[error("the decoder failed")]
    Crashed,
    /// The downloaded file could not be read.
    #[error("downloaded file not read: {0}")]
    File(std::io::ErrorKind),
}
