//! Requests of protocol 6 received on the WebSocket (F233, F236, F255 to
//! F259). Those of T82 (GIF library) still answer `invalid_state`.

use disvoice_protocol::{BeginUpload, ErrorCode, FileRequest, RequestId, ServerMessage};

use super::lifecycle;
use super::store;
use crate::cleanup;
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
        FileRequest::SetChannelRetention {
            channel_id,
            keep_files,
            keep_messages,
        } => {
            let kept = (keep_files, keep_messages);
            crate::layout::set_retention(context, caller, channel_id, kept).await
        }
        FileRequest::SetStorageLimits(limits) => {
            cleanup::set_storage_limits(context, caller, limits).await
        }
        FileRequest::FetchStorage => cleanup::fetch_storage(context, caller, request_id).await,
        FileRequest::PlanCleanup { target } => {
            cleanup::plan_cleanup(context, caller, request_id, target).await
        }
        FileRequest::ApplyCleanup(request) => {
            cleanup::apply_cleanup(context, caller, request_id, request).await
        }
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
    let upload_id = context
        .database
        .call(move |db| store::begin(db, (session, viewer), request, now))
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
