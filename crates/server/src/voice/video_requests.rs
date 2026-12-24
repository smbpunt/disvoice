//! Requests of protocol 12 on the videos of a voice channel: the views of a
//! viewer (`views`) and the change of a share. The others answer
//! `invalid_state` until their tasks.

use disvoice_protocol::{ErrorCode, VideoRequest};

use super::{ShareOrder, views};
use crate::net::Context;
use crate::net::dispatch::Caller;

/// Handles a request of the videos.
///
/// `update_share` asks for no right again: a share in progress is allowed,
/// a right that leaves stops it (F119).
pub(crate) async fn handle(
    context: &Context,
    caller: Caller,
    request: VideoRequest,
) -> Result<(), ErrorCode> {
    let who = caller.participant();
    let order = match request {
        VideoRequest::SetVideoViews { views } => {
            views::check(caller.user_id, &views)?;
            ShareOrder::SetViews(who, views)
        }
        VideoRequest::UpdateShare { source, audio } => ShareOrder::Update { who, source, audio },
        VideoRequest::StartWebcam
        | VideoRequest::StopWebcam { .. }
        | VideoRequest::SetVideoLimits { .. } => return Err(ErrorCode::InvalidState),
    };
    context.voice.share(order).await
}
