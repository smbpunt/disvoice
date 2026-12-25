//! File transfers with the server (F229, F237, F243): HTTP/1.1 on the
//! WebSocket's port, over a TLS connection pinned to the session's
//! certificate, the session token in `Authorization` only. One connection
//! per upload, a few kept open for the reads. The bytes to send are read from the disk by pieces of
//! 256 KiB (an image prepared in memory is sent from memory); received
//! bytes are written as they come into the download folder, under a safe
//! and free name.
//!
//! The network sits behind [`FileTransport`]: [`HttpTransport`] talks to
//! the server, the test transport plays its answers.

mod body;
mod connect;
#[cfg(test)]
pub(crate) mod fake;
mod http;
mod replace;
mod reserve;
mod save;

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use disvoice_protocol::{AvatarId, FileId, GifId, PreviewPictureId, ThemeId, UploadId};
use futures_util::future::BoxFuture;
use futures_util::stream::BoxStream;
use hyper::StatusCode;
use hyper::body::Bytes;

use crate::servers::FileAccess;
pub(crate) use http::HttpTransport;
pub(crate) use replace::replace;
pub(crate) use save::{Saved, save};

/// Size of a read from the disk, and of a piece sent from memory.
pub(crate) const PIECE_BYTES: usize = 256 * 1024;

/// What an upload sends to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum UploadPart {
    /// `PUT /uploads/<id>`: the file.
    File(UploadId),
    /// `PUT /uploads/<id>/thumbnail`: the thumbnail of an image.
    Thumbnail(UploadId),
}

impl UploadPart {
    /// Path of the request: identifiers only, never the token.
    pub(crate) fn path(self) -> String {
        match self {
            Self::File(id) => format!("/uploads/{}", id.get()),
            Self::Thumbnail(id) => format!("/uploads/{}/thumbnail", id.get()),
        }
    }
}

/// The system's Downloads folder: `Downloads` in the user's folder
/// (macOS, Windows, most Linux desktops); `None` without a user folder.
pub(crate) fn system_downloads() -> Option<PathBuf> {
    std::env::home_dir().map(|home| home.join("Downloads"))
}

/// What a download or a thumbnail is asked for: a file of a message, a
/// GIF of the library by its opaque identifier (F254), never by a
/// `FileId`, a picture of a link preview by its own (F388, F427), never
/// by an address, or the background image of the theme of the server by the
/// identifier of that theme (F509).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Remote {
    /// `GET /files/<id>`.
    File(FileId),
    /// `GET /gifs/<id>`.
    Gif(GifId),
    /// `GET /previews/<id>`.
    Preview(PreviewPictureId),
    /// `GET /themes/<id>`.
    Theme(ThemeId),
}

/// Most bytes of the display version of a direct image link (F388); its
/// thumbnail weighs at most `MAX_THUMBNAIL_BYTES`, like the others.
pub(crate) const MAX_PREVIEW_PICTURE_BYTES: u64 = 1024 * 1024;

impl Remote {
    /// Path of its bytes: identifiers only, never the token.
    pub(crate) fn path(&self) -> String {
        match self {
            Self::File(file) => format!("/files/{}", file.get()),
            Self::Gif(gif) => format!("/gifs/{}", gif.as_str()),
            Self::Preview(picture) => format!("/previews/{}", picture.as_str()),
            Self::Theme(theme) => format!("/themes/{}", theme.to_hex()),
        }
    }

    /// Path of its thumbnail. A picture of a preview has none of its own:
    /// its thumbnail is another picture, with its own identifier, so its
    /// path is its own. A theme has none, and is never asked for one.
    pub(crate) fn thumbnail_path(&self) -> String {
        match self {
            Self::File(_) | Self::Gif(_) => format!("{}/thumbnail", self.path()),
            Self::Preview(_) | Self::Theme(_) => self.path(),
        }
    }

    /// Is the size given to [`FileTransport::download`] the exact size of
    /// the body? A file, a GIF or a theme announces its size; a picture of a preview
    /// does not, and the size given is the most it may weigh.
    pub(crate) fn exact_size(&self) -> bool {
        match self {
            Self::File(_) | Self::Gif(_) | Self::Theme(_) => true,
            Self::Preview(_) => false,
        }
    }
}

/// Path of a profile picture (F300): its identifier only, never the token.
pub(crate) fn photo_path(avatar: &AvatarId) -> String {
    format!("/avatars/{}", avatar.as_str())
}

/// Bytes to send.
#[derive(Clone, PartialEq, Eq)]
pub(crate) enum Content {
    /// The file on the disk, read by pieces: `size` bytes, as measured when
    /// it was attached, are announced and sent; a file whose size changed
    /// since fails the upload ([`TransferError::Changed`]).
    Disk { path: PathBuf, size: u64 },
    /// Bytes already in memory: an image prepared, a pasted image, a
    /// thumbnail.
    Memory(Arc<[u8]>),
}

impl Content {
    /// Bytes announced in `Content-Length`.
    pub(crate) fn len(&self) -> u64 {
        match self {
            Self::Disk { size, .. } => *size,
            Self::Memory(bytes) => bytes.len() as u64,
        }
    }
}

impl std::fmt::Debug for Content {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Disk { path, size } => write!(f, "Disk({}, {size} bytes)", path.display()),
            Self::Memory(bytes) => write!(f, "Memory({} bytes)", bytes.len()),
        }
    }
}

/// Bytes sent or received so far, read by the engine to draw the bars.
#[derive(Debug, Clone, Default)]
pub(crate) struct Progress(Arc<AtomicU64>);

impl Progress {
    /// Bytes counted.
    pub(crate) fn get(&self) -> u64 {
        self.0.load(Ordering::Relaxed)
    }

    pub(crate) fn add(&self, bytes: u64) {
        self.0.fetch_add(bytes, Ordering::Relaxed);
    }
}

/// Body of a download, as it arrives.
pub(crate) struct Incoming {
    /// Expected length: the attachment's size, which `Content-Length` matched.
    pub(crate) length: u64,
    /// Pieces, in order.
    pub(crate) pieces: BoxStream<'static, Result<Bytes, TransferError>>,
}

/// Why a transfer did not end.
#[derive(Debug, thiserror::Error)]
pub(crate) enum TransferError {
    /// The server answered with this status (`401`, `404`, `413`, `429`,
    /// `503`…).
    #[error("server answered {0}")]
    Refused(StatusCode),
    /// Connection, TLS or HTTP failure, or a stalled transfer.
    #[error("network: {0}")]
    Network(String),
    /// Reading or writing a file of this computer.
    #[error("file: {0}")]
    Disk(#[from] std::io::Error),
    /// The download folder does not exist.
    #[error("download folder missing")]
    NoFolder,
    /// No free name left in the folder ("name (9999)").
    #[error("no free name in the download folder")]
    NoFreeName,
    /// Fewer or more bytes than expected (the size of the attachment).
    #[error("received {received} bytes of {expected}")]
    Length { received: u64, expected: u64 },
    /// The file to send no longer has the size measured when attached.
    #[error("file changed since it was attached")]
    Changed,
}

impl TransferError {
    pub(crate) fn network(error: impl std::fmt::Display) -> Self {
        Self::Network(error.to_string())
    }
}

/// The network of the transfers, seen from the engine. The futures end
/// when the transfer is over; dropping one stops its transfer at once
/// (request dropped, connection task interrupted).
pub(crate) trait FileTransport: Send + Sync {
    /// Sends `content` to `part`; `progress` counts the bytes handed to
    /// the connection.
    fn upload(
        &self,
        access: FileAccess,
        part: UploadPart,
        content: Content,
        progress: Progress,
    ) -> BoxFuture<'static, Result<(), TransferError>>;

    /// Asks for `remote`, of `size` bytes (its announced size): any other
    /// `Content-Length` is refused before anything is written; the pieces
    /// follow in [`Incoming`]. For a picture of a preview, `size` is the
    /// most it may weigh ([`Remote::exact_size`]).
    fn download(
        &self,
        access: FileAccess,
        remote: Remote,
        size: u64,
    ) -> BoxFuture<'static, Result<Incoming, TransferError>>;

    /// Asks for the thumbnail of picture `remote` (F240): a `Content-Length`
    /// above `MAX_THUMBNAIL_BYTES` is refused before anything is read.
    fn thumbnail(
        &self,
        access: FileAccess,
        remote: Remote,
    ) -> BoxFuture<'static, Result<Incoming, TransferError>>;

    /// Asks for the profile picture `avatar` (F300, F303): a
    /// `Content-Length` above `MAX_AVATAR_BYTES` is refused before
    /// anything is read.
    fn photo(
        &self,
        access: FileAccess,
        avatar: AvatarId,
    ) -> BoxFuture<'static, Result<Incoming, TransferError>>;
}

#[cfg(test)]
mod tests {
    use super::*;

    /// No token in an address: paths carry identifiers only.
    #[test]
    fn paths_carry_identifiers_only() {
        let upload = UploadId::new(12).expect("identifier");
        assert_eq!(UploadPart::File(upload).path(), "/uploads/12");
        assert_eq!(
            UploadPart::Thumbnail(upload).path(),
            "/uploads/12/thumbnail"
        );
        let file = Remote::File(FileId::new(3).expect("identifier"));
        assert_eq!(file.path(), "/files/3");
        assert_eq!(file.thumbnail_path(), "/files/3/thumbnail");
        let gif = Remote::Gif(GifId::new("a1b2".to_owned()).expect("identifier"));
        assert_eq!(gif.path(), "/gifs/a1b2");
        assert_eq!(gif.thumbnail_path(), "/gifs/a1b2/thumbnail");
        let preview = Remote::Preview(PreviewPictureId::new("p_1-Z").expect("identifier"));
        assert_eq!(preview.path(), "/previews/p_1-Z");
        assert_eq!(preview.thumbnail_path(), "/previews/p_1-Z");
        let theme = Remote::Theme(ThemeId::from_bytes([0xA5; 16]));
        assert_eq!(theme.path(), format!("/themes/{}", "a5".repeat(16)));
        let avatar = AvatarId::new("x_9-Z").expect("identifier");
        assert_eq!(photo_path(&avatar), "/avatars/x_9-Z");
    }
}
