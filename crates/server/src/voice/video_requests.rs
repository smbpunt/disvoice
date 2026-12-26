//! Requests on the videos of a voice channel, shares and webcams (F117 to
//! F124, F456 to F477), without media: rights (`rights`), right of the
//! channel, then passing to the voice task, which holds the rules (`shares`,
//! `webcams`, `views`).

use disvoice_protocol::{
    ChannelId, ErrorCode, ShareAudio, ShareEnd, ShareSource, ShareStopReason, VideoKind,
    VideoRequest,
};

use super::requests::{current_role, read_layout, voice_channel};
use super::{VideoId, VideoOrder, views};
use crate::net::Context;
use crate::net::dispatch::Caller;
use crate::rights::{Action, Ownership, authorize, authorize_video, video_policy};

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
        VideoRequest::StartWebcam => {
            let order = |channel| VideoOrder::StartWebcam { who, channel };
            start(context, caller, VideoKind::Webcam, order).await
        }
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

/// `start_share`: full channel, `share_limit_reached`.
pub(crate) async fn start_share(
    context: &Context,
    caller: Caller,
    source: ShareSource,
    audio: ShareAudio,
) -> Result<(), ErrorCode> {
    let who = caller.participant();
    let order = |channel| VideoOrder::StartShare {
        who,
        channel,
        source,
        audio,
    };
    start(context, caller, VideoKind::Share, order).await
}

/// `caller` starts a video of this kind in their channel: outside voice or
/// already on, `invalid_state`; channel right refused, `forbidden`; full
/// channel, the code of its kind.
///
/// The right is re-verified after the announcement: a change of right that
/// arrived in the meantime stops the video right away (`not_allowed`).
async fn start(
    context: &Context,
    caller: Caller,
    kind: VideoKind,
    order: impl FnOnce(ChannelId) -> VideoOrder,
) -> Result<(), ErrorCode> {
    let channel = context
        .voice
        .seat_of(caller.participant())
        .await?
        .ok_or(ErrorCode::InvalidState)?;
    let layout = read_layout(context).await?;
    let channel_kind = voice_channel(&layout, channel)?.kind;
    let policy = video_policy(channel_kind, kind);
    // Role from the registry: a very recent promotion or demotion
    // already counts.
    authorize_video(current_role(context, caller).await?, policy)?;
    context.voice.video(order(channel)).await?;
    crate::view::stop_unallowed_videos(context).await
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
    let ownership = Ownership::of(caller.user_id, video.user);
    let role = current_role(context, caller).await?;
    authorize(role, Action::StopVideo(ownership))?;
    let order = VideoOrder::StopOne(video, stop_reason(ownership, claimed));
    context.voice.video(order).await
}

/// Reason for the stop of a video requested by its sender or by an admin
/// (F124, F477). The client of the sharer alone knows that its window closed
/// (F555): nobody else is believed, and the stop itself is never refused for it.
fn stop_reason(ownership: Ownership, claimed: ShareEnd) -> ShareStopReason {
    match (ownership, claimed) {
        (Ownership::Own, ShareEnd::Requested) => ShareStopReason::Stopped,
        (Ownership::Own, ShareEnd::SourceClosed) => ShareStopReason::SourceClosed,
        (Ownership::Others, ShareEnd::Requested | ShareEnd::SourceClosed) => {
            ShareStopReason::StoppedByAdmin
        }
    }
}
