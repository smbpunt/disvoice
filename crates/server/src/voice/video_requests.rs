//! Requests of protocol 12 on the videos of a voice channel. Only
//! `set_video_views` is served, with a single view (`views`); the others
//! answer `invalid_state`.

use disvoice_protocol::{ErrorCode, VideoRequest, VideoViews};

use super::ShareOrder;
use super::views::watched_sharer;
use crate::net::Context;
use crate::net::dispatch::Caller;

/// Handles a request of the videos.
pub(crate) async fn handle(
    context: &Context,
    caller: Caller,
    request: VideoRequest,
) -> Result<(), ErrorCode> {
    match request {
        VideoRequest::SetVideoViews { views } => set_views(context, caller, &views).await,
        VideoRequest::UpdateShare { .. }
        | VideoRequest::StartWebcam
        | VideoRequest::StopWebcam { .. }
        | VideoRequest::SetVideoLimits { .. } => Err(ErrorCode::InvalidState),
    }
}

/// `set_video_views`: watches this share in place of the previous one, or
/// nothing any more. A list that watches nothing is always accepted.
async fn set_views(context: &Context, caller: Caller, views: &VideoViews) -> Result<(), ErrorCode> {
    let who = caller.participant();
    let order = match watched_sharer(caller.user_id, views)? {
        Some(sharer) => ShareOrder::Watch(who, sharer),
        None => ShareOrder::Unwatch(who),
    };
    context.voice.share(order).await
}
