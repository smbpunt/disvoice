//! Requests of protocol 6 received on the WebSocket (F233, F236, F250 to
//! F259).

use disvoice_protocol::{
    BeginUpload, ErrorCode, FileRequest, RequestId, ServerMessage, UploadTarget,
};

use super::lifecycle;
use super::store;
use crate::net::dispatch::Caller;
use crate::net::{Context, internal};
use crate::{cleanup, gifs};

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
        FileRequest::FetchGifs(request) => gifs::fetch(context, caller, request_id, request).await,
        FileRequest::SendGif(request) => gifs::send(context, caller, request).await,
        FileRequest::ImportGif(request) => gifs::import(context, caller, request).await,
        FileRequest::RenameGif(request) => gifs::rename(context, caller, request).await,
        FileRequest::RemoveGif { gif_id } => gifs::remove(context, caller, gif_id).await,
        FileRequest::SetGifLibrary { state } => gifs::set_state(context, caller, state).await,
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
    // Provisional (T119): the picture of the server comes with T128.
    if matches!(request.target(), UploadTarget::ServerPhoto) {
        return Err(ErrorCode::InvalidState);
    }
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
