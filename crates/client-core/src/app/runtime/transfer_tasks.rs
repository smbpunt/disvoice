//! The tasks of the transfers: one upload, one download, each ending with
//! its session.

use std::sync::Arc;

use disvoice_protocol::AvatarId;
use futures_util::StreamExt as _;
use futures_util::future::BoxFuture;
use tokio::sync::{mpsc, watch};

use crate::app::backdrop::BackdropPicture;
use crate::app::model::transfers::TransferEvent;
use crate::app::model::transfers::downloads::{DownloadOrder, SaveMode};
use crate::app::model::transfers::pictures::{FetchOrder, FetchPart};
use crate::app::model::transfers::sending::{UploadOrder, request_why};
use crate::app::themes::server::image;
use crate::app::themes::server::session::{Fetched, ImageOrder};
use crate::files::display::{PictureUse, decode_still};
use crate::files::picture_id::PictureId;
use crate::files::transfer::{
    Content, FileTransport, Incoming, Progress, Remote, Saved, TransferError, UploadPart, replace,
    save,
};
use crate::i18n::TransferWhy;
use crate::servers::{FileAccess, PendingUpload, RequestError};

/// What an upload task needs from the engine.
pub(super) struct UploadJob {
    pub(super) order: UploadOrder,
    pub(super) begun: Result<PendingUpload, RequestError>,
    pub(super) access: Option<FileAccess>,
    pub(super) progress: Progress,
    pub(super) stop: watch::Receiver<bool>,
}

/// Where a task tells its outcome, marked with its number: the outcome of
/// a task cancelled or replaced meanwhile is told under a number no
/// longer kept, and dropped.
#[derive(Clone)]
pub(super) struct Reporter {
    pub(super) task: u64,
    pub(super) done: mpsc::UnboundedSender<(u64, TransferEvent)>,
}

impl Reporter {
    /// Engine stopped: nobody left to tell.
    pub(super) fn send(&self, event: TransferEvent) {
        let _ = self.done.send((self.task, event));
    }
}

/// `upload_ready`, then the bytes of the file and of its thumbnail; ends
/// with the session.
pub(super) async fn upload(
    transport: &dyn FileTransport,
    job: UploadJob,
    done: &Reporter,
) -> Result<(), TransferWhy> {
    let UploadJob {
        order,
        begun,
        access,
        progress,
        mut stop,
    } = job;
    let pending = begun.map_err(|error| request_why(&error))?;
    let access = access.ok_or(TransferWhy::Lost)?;
    let ended = access.life.ended();
    tokio::pin!(ended);
    let upload = tokio::select! {
        answer = pending => answer.map_err(|error| request_why(&error))?,
        () = &mut ended => return Err(TransferWhy::Lost),
    };
    done.send(TransferEvent::Begun {
        server: order.server,
        send: order.send,
        index: order.index,
        upload,
    });
    let stopped = async move {
        // A dropped sender also stops it: its transfer is no longer kept.
        let _ = stop.wait_for(|stopped| *stopped).await;
    };
    let sending = async {
        let file = UploadPart::File(upload);
        let sent = transport.upload(access.clone(), file, order.content, progress);
        sent.await.map_err(|error| why(error, &access))?;
        if let Some(thumbnail) = order.thumbnail {
            let part = UploadPart::Thumbnail(upload);
            let content = Content::Memory(thumbnail);
            let sent = transport.upload(access.clone(), part, content, Progress::default());
            sent.await.map_err(|error| why(error, &access))?;
        }
        Ok(())
    };
    tokio::select! {
        biased;
        () = stopped => Err(TransferWhy::Lost),
        () = ended => Err(TransferWhy::Lost),
        outcome = sending => outcome,
    }
}

/// The file's bytes, written into its folder; ends with the session.
pub(super) async fn download(
    transport: &dyn FileTransport,
    order: DownloadOrder,
    access: Option<FileAccess>,
    progress: Progress,
) -> Result<Saved, TransferWhy> {
    let access = access.filter(|access| !access.life.is_over());
    let access = access.ok_or(TransferWhy::Lost)?;
    let ended = access.life.ended();
    let receiving = async {
        let remote = Remote::File(order.file);
        let incoming = transport.download(access.clone(), remote, order.size);
        let incoming = incoming.await.map_err(|error| why(error, &access))?;
        let saved = match order.mode {
            SaveMode::FreeName => save(order.folder, order.name, incoming, progress).await,
            SaveMode::Replace => replace(order.folder, order.name, incoming, progress).await,
        };
        saved.map_err(|error| why(error, &access))
    };
    tokio::select! {
        outcome = receiving => outcome,
        () = ended => Err(TransferWhy::Lost),
    }
}

/// A picture's bytes, into memory; ends with the session. A picture is
/// never fetched without a live session: nothing is sent with a token the
/// server refused. A picture of a preview is decoded once here, off the
/// engine, under the bounds of its use (F427): one that cannot be shown
/// fails, and its card shows no thumbnail.
pub(super) async fn fetch(
    transport: &dyn FileTransport,
    order: FetchOrder,
    access: Option<FileAccess>,
) -> Result<Arc<[u8]>, TransferWhy> {
    let checked = match order.picture {
        PictureId::File(_) => None,
        PictureId::Preview(_) => Some(match order.part {
            FetchPart::Thumbnail => PictureUse::Thumbnail,
            FetchPart::Whole => PictureUse::Viewer,
        }),
    };
    let wanted = (order.picture.remote(), order.part, order.size);
    let bytes = fetch_remote(transport, wanted, access).await?;
    match checked {
        None => Ok(bytes),
        Some(usage) => shown(bytes, usage).await,
    }
}

/// `bytes`, if they decode for `usage`: decoded on a thread of their own,
/// then dropped (the interface decodes them again to draw them).
async fn shown(bytes: Arc<[u8]>, usage: PictureUse) -> Result<Arc<[u8]>, TransferWhy> {
    let decoded = Arc::clone(&bytes);
    let decoded = tokio::task::spawn_blocking(move || decode_still(&decoded, usage).map(drop))
        .await
        .map_err(|_| TransferWhy::Unreadable)?;
    match decoded {
        Ok(()) => Ok(bytes),
        Err(error) => {
            tracing::info!("preview picture not shown: {error}");
            Err(TransferWhy::Unreadable)
        }
    }
}

/// The background image of a server's theme, into memory; ends with the
/// session. Only the announced one gets through: it is checked, then decoded
/// once, off the engine (F507).
pub(super) async fn fetch_theme_image(
    transport: &dyn FileTransport,
    order: ImageOrder,
    access: Option<FileAccess>,
) -> Fetched {
    let ImageOrder {
        theme, announced, ..
    } = order;
    let wanted = (Remote::Theme(theme), FetchPart::Whole, announced.size.get());
    let Ok(bytes) = fetch_remote(transport, wanted, access).await else {
        return Fetched::Failed;
    };
    let picture = BackdropPicture::new(bytes);
    let received = picture.clone();
    let checked = tokio::task::spawn_blocking(move || image::check(&received, &announced)).await;
    match checked {
        Ok(Ok(())) => Fetched::Whole(picture),
        Ok(Err(fault)) => {
            tracing::warn!("image of a server's theme ignored: {fault}");
            Fetched::Refused
        }
        Err(error) => {
            tracing::warn!("image of a server's theme not checked: {error}");
            Fetched::Failed
        }
    }
}

/// A profile picture's bytes, into memory; ends with the session (F300,
/// F303).
pub(super) async fn fetch_photo(
    transport: &dyn FileTransport,
    avatar: AvatarId,
    access: Option<FileAccess>,
) -> Result<Arc<[u8]>, TransferWhy> {
    receive(access, |access| transport.photo(access, avatar)).await
}

/// The bytes of `remote` (its thumbnail, or the whole of its `size`
/// bytes), into memory; ends with the session.
pub(super) async fn fetch_remote(
    transport: &dyn FileTransport,
    (remote, part, size): (Remote, FetchPart, u64),
    access: Option<FileAccess>,
) -> Result<Arc<[u8]>, TransferWhy> {
    receive(access, |access| match part {
        FetchPart::Thumbnail => transport.thumbnail(access, remote),
        FetchPart::Whole => transport.download(access, remote, size),
    })
    .await
}

/// The bytes `ask` receives, into memory, while the session lives.
async fn receive(
    access: Option<FileAccess>,
    ask: impl FnOnce(FileAccess) -> BoxFuture<'static, Result<Incoming, TransferError>>,
) -> Result<Arc<[u8]>, TransferWhy> {
    let access = access.filter(|access| !access.life.is_over());
    let access = access.ok_or(TransferWhy::Lost)?;
    let ended = access.life.ended();
    let receiving = async {
        let incoming = ask(access.clone()).await;
        let incoming = incoming.map_err(|error| why(error, &access))?;
        collect(incoming).await.map_err(|error| why(error, &access))
    };
    tokio::select! {
        outcome = receiving => outcome,
        () = ended => Err(TransferWhy::Lost),
    }
}

/// The pieces of `incoming`, exactly its announced length.
async fn collect(incoming: Incoming) -> Result<Arc<[u8]>, TransferError> {
    let Incoming { length, mut pieces } = incoming;
    let expected = usize::try_from(length).map_err(|_| TransferError::Length {
        received: length,
        expected: 0,
    })?;
    let mut bytes = Vec::with_capacity(expected);
    while let Some(piece) = pieces.next().await {
        let piece = piece?;
        if bytes.len() + piece.len() > expected {
            let received = (bytes.len() + piece.len()) as u64;
            return Err(TransferError::Length {
                received,
                expected: length,
            });
        }
        bytes.extend_from_slice(&piece);
    }
    if bytes.len() != expected {
        let received = bytes.len() as u64;
        return Err(TransferError::Length {
            received,
            expected: length,
        });
    }
    Ok(bytes.into())
}

/// Why a transfer failed, in the user's words. A `401` means the token's
/// session is over: every transfer of that session stops, and none starts
/// before the next `welcome` (five refused tokens would block the address).
fn why(error: TransferError, access: &FileAccess) -> TransferWhy {
    tracing::info!("file transfer failed: {error}");
    match error {
        TransferError::Refused(status) if status == hyper::StatusCode::UNAUTHORIZED => {
            access.life.revoke();
            TransferWhy::Lost
        }
        TransferError::Refused(status) => TransferWhy::Status(status.as_u16()),
        TransferError::Network(_) | TransferError::Length { .. } => TransferWhy::Network,
        TransferError::Changed => TransferWhy::Changed,
        TransferError::Disk(_) => TransferWhy::Disk,
        TransferError::NoFolder => TransferWhy::NoFolder,
        TransferError::NoFreeName => TransferWhy::NoFreeName,
    }
}

#[cfg(test)]
mod tests {
    use futures_util::stream;
    use hyper::body::Bytes;

    use super::*;

    fn incoming(pieces: &[&'static [u8]], length: u64) -> Incoming {
        let pieces: Vec<Result<Bytes, TransferError>> = pieces
            .iter()
            .map(|piece| Ok(Bytes::from_static(piece)))
            .collect();
        Incoming {
            length,
            pieces: stream::iter(pieces).boxed(),
        }
    }

    #[tokio::test]
    async fn a_picture_is_collected_whole() {
        let bytes = collect(incoming(&[b"pix", b"els"], 6)).await;
        assert_eq!(bytes.ok().as_deref(), Some(&b"pixels"[..]));
    }

    /// A body longer than announced is refused as soon as it goes beyond,
    /// never held whole.
    #[tokio::test]
    async fn a_longer_body_is_refused() {
        let error = collect(incoming(&[b"pix", b"els", b"more"], 4)).await;
        assert!(
            matches!(
                error,
                Err(TransferError::Length {
                    received: 6,
                    expected: 4
                })
            ),
            "{error:?}"
        );
    }

    #[tokio::test]
    async fn a_shorter_body_is_refused() {
        let error = collect(incoming(&[b"pix"], 6)).await;
        assert!(
            matches!(
                error,
                Err(TransferError::Length {
                    received: 3,
                    expected: 6
                })
            ),
            "{error:?}"
        );
    }
}
