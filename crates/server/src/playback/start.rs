//! Requests that launch something (F515 to F520): what the caller may not do
//! is refused with an error code; the rest is acknowledged, then answered by
//! `playback_queued` or `playback_failed`.

use disvoice_protocol::{
    ChannelId, ErrorCode, FeatureState, PlaybackEvent, PlaybackFailure, PlaybackMedia,
    PlaybackTarget, RequestId, ServerMessage,
};

use super::admin::current;
use super::launch::check;
use super::launches::Demand;
use crate::chat::launch::{require_writable, shown_video};
use crate::net::dispatch::Caller;
use crate::net::{Context, internal};

/// `start_playback`: from a text channel where the caller writes, for the
/// voice channel where this session is, if they may launch there. YouTube is
/// asked once the request is acknowledged.
pub(super) async fn start(
    context: &Context,
    caller: Caller,
    request_id: RequestId,
    text_channel: ChannelId,
    (media, target): (PlaybackMedia, PlaybackTarget),
) -> Result<(), ErrorCode> {
    require_writable(context, caller, text_channel).await?;
    let seat = context.voice.seat_of(caller.participant()).await?;
    let voice_channel = seat.ok_or(ErrorCode::InvalidState)?;
    check(context, caller.user_id, (voice_channel, text_channel)).await?;
    let video_id = match target {
        PlaybackTarget::Video { video_id } => Some(video_id),
        PlaybackTarget::Message { message_id } => {
            Some(shown_video(context, caller, text_channel, message_id).await?)
        }
        // Only the music program reads a playlist (F546).
        PlaybackTarget::Playlist { .. } => None,
    };
    let video_id = match (media, video_id) {
        (PlaybackMedia::Video, Some(video_id)) => video_id,
        (PlaybackMedia::Video, None) | (PlaybackMedia::Music, _) => {
            return without_music(context, caller, request_id).await;
        }
    };
    let demand = Demand {
        session: caller.session(),
        request_id,
        voice_channel,
        text_channel,
        video_id,
    };
    context.launches.send(demand).await
}

/// `search_playback`: only the music program searches (F517, F546).
pub(super) async fn search(
    context: &Context,
    caller: Caller,
    request_id: RequestId,
) -> Result<(), ErrorCode> {
    match current(context).await?.state {
        FeatureState::Enabled => without_music(context, caller, request_id).await,
        FeatureState::Disabled => Err(ErrorCode::InvalidState),
    }
}

/// Answers a request that needs the music program. None can connect yet
/// (T220): the one declared is absent.
async fn without_music(
    context: &Context,
    caller: Caller,
    request_id: RequestId,
) -> Result<(), ErrorCode> {
    let reason = match current(context).await?.companion_key {
        Some(_) => PlaybackFailure::MusicUnavailable,
        None => PlaybackFailure::MusicNotInstalled,
    };
    let event = PlaybackEvent::PlaybackFailed { request_id, reason };
    let message = ServerMessage::Playback(event);
    let sent = context.hub.answer(caller.session(), message);
    sent.await.map_err(internal)
}
