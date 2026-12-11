//! The tasks of the transfers: one upload, one download, each ending with
//! its session.

use tokio::sync::{mpsc, watch};

use crate::app::model::transfers::TransferEvent;
use crate::app::model::transfers::downloads::DownloadOrder;
use crate::app::model::transfers::sending::{UploadOrder, request_why};
use crate::files::transfer::{
    Content, FileTransport, Progress, Saved, TransferError, UploadPart, save,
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

/// `upload_ready`, then the bytes of the file and of its thumbnail; ends
/// with the session.
pub(super) async fn upload(
    transport: &dyn FileTransport,
    job: UploadJob,
    done: &mpsc::UnboundedSender<TransferEvent>,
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
    let _ = done.send(TransferEvent::Begun {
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
        let incoming = transport.download(access.clone(), order.file, order.size);
        let incoming = incoming.await.map_err(|error| why(error, &access))?;
        save(order.folder, order.name, incoming, progress)
            .await
            .map_err(|error| why(error, &access))
    };
    tokio::select! {
        outcome = receiving => outcome,
        () = ended => Err(TransferWhy::Lost),
    }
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
