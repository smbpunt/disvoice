//! Requests on the videos of a voice channel, shares and webcams (F117 to
//! F124, F456 to F477), without media: passed to the voice task, which judges
//! the rights and holds the rules (`shares`, `webcams`, `views`).

use disvoice_protocol::{ErrorCode, ShareAudio, ShareEnd, ShareSource, VideoRequest};

use super::{VideoId, VideoOrder, views};
use crate::net::Context;
use crate::net::dispatch::Caller;

/// Handles a request of protocol 12; those of an admin on the settings go to
/// `layout` (F469) and `video_limits` (F470, F472, F473).
///
/// `update_share` asks for no right again: a share in progress is allowed,
/// a right that leaves stops it (F119).
pub(crate) async fn handle(
    context: &Context,
    caller: Caller,
    request: VideoRequest,
) -> Result<(), ErrorCode> {
    let who = caller.participant();
    match request {
        VideoRequest::SetVideoViews { views } => {
            views::check(caller.user_id, &views)?;
            context.voice.video(VideoOrder::SetViews(who, views)).await
        }
        VideoRequest::UpdateShare { source, audio } => {
            let order = VideoOrder::UpdateShare { who, source, audio };
            context.voice.video(order).await
        }
        VideoRequest::StartWebcam => context.voice.video(VideoOrder::StartWebcam(who)).await,
        VideoRequest::StopWebcam { user_id } => {
            let video = VideoId::webcam(user_id);
            stop(context, caller, video, ShareEnd::Requested).await
        }
        VideoRequest::SetChannelWebcam { channel_id, policy } => {
            crate::layout::set_webcam(context, caller, channel_id, policy).await
        }
        VideoRequest::SetVideoLimits { limits } => {
            crate::video_limits::set(context, caller, limits).await
        }
    }
}

/// `start_share`: outside voice or already on, `invalid_state`; right of the
/// channel refused, `forbidden`; full channel, `share_limit_reached`.
pub(crate) async fn start_share(
    context: &Context,
    caller: Caller,
    source: ShareSource,
    audio: ShareAudio,
) -> Result<(), ErrorCode> {
    let who = caller.participant();
    let order = VideoOrder::StartShare { who, source, audio };
    context.voice.video(order).await
}

/// `stop_share` and `stop_webcam`: their own video, or that of another for an
/// admin (F124, F477); `not_found` if it is not on. `claimed`: why, according
/// to the caller.
pub(crate) async fn stop(
    context: &Context,
    caller: Caller,
    video: VideoId,
    claimed: ShareEnd,
) -> Result<(), ErrorCode> {
    let by = caller.user_id;
    let order = VideoOrder::Stop { by, video, claimed };
    context.voice.video(order).await
}
