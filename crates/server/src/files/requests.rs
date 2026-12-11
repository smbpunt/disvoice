//! Requests of protocol 6 received on the WebSocket (F233, F236). Those of
//! T80 (storage, quotas, cleanups) and T82 (GIF library) still answer
//! `invalid_state`.

use disvoice_protocol::{
    BeginUpload, ErrorCode, FileLimits, FileRequest, RequestId, ServerMessage,
};

use super::lifecycle;
use super::store;
use crate::net::dispatch::Caller;
use crate::net::{Context, internal};

/// Handles a request of protocol 6. Exhaustive and without wildcard: a new
/// request forces a decision here.
pub(crate) async fn handle(
    context: &Context,
    caller: Caller,
    request_id: RequestId,
    request: FileRequest,
) -> Result<(), ErrorCode> {
    match request {
        FileRequest::BeginUpload(request) => {
            begin_upload(context, caller, request_id, request).await
        }
        FileRequest::CancelUpload { upload_id } => {
            lifecycle::cancel(context, caller.session(), upload_id).await
        }
        FileRequest::SetChannelFiles { channel_id, files } => {
            crate::layout::set_files(context, caller, channel_id, files).await
        }
        // T80: storage, quotas, cleanups and retention.
        FileRequest::SetChannelRetention { .. }
        | FileRequest::SetStorageLimits(_)
        | FileRequest::FetchStorage
        | FileRequest::PlanCleanup { .. }
        | FileRequest::ApplyCleanup(_) => Err(ErrorCode::InvalidState),
        // T82: GIF library.
        FileRequest::FetchGifs(_)
        | FileRequest::SendGif(_)
        | FileRequest::ImportGif(_)
        | FileRequest::RenameGif(_)
        | FileRequest::RemoveGif { .. }
        | FileRequest::SetGifLibrary { .. } => Err(ErrorCode::InvalidState),
    }
}

/// `begin_upload`: reserves the upload, then answers `upload_ready` right
/// after the `ack` (F233). Expired uploads go first, so that they no longer
/// count for the session.
async fn begin_upload(
    context: &Context,
    caller: Caller,
    request_id: RequestId,
    request: BeginUpload,
) -> Result<(), ErrorCode> {
    lifecycle::expire(context).await?;
    let viewer = crate::chat::viewer_of(context, caller).await?;
    let (session, now) = (caller.session(), context.clock.now());
    // T80 makes the maximum size adjustable (F259).
    let limits = FileLimits::default();
    let upload_id = context
        .database
        .call(move |db| store::begin(db, (session, viewer), request, limits, now))
        .await
        .map_err(internal)?
        .map_err(ErrorCode::from)?;
    let ready = ServerMessage::UploadReady {
        request_id,
        upload_id,
    };
    context
        .hub
        .send_to(caller.user_id, ready)
        .await
        .map_err(internal)
}
