//! Requests that launch something (F515 to F520): what the caller may not do
//! is refused with an error code; the rest is acknowledged, then answered by
//! `playback_queued`, `playback_search_results` or `playback_failed`.

use disvoice_protocol::{
    ChannelId, ErrorCode, FeatureState, PlaybackEvent, PlaybackFailure, PlaybackMedia,
    PlaybackSearch, PlaybackTarget, RequestId, ServerMessage, VideoId,
};

use super::admin::current;
use super::find::Wanted;
use super::launch::{Place, check};
use super::launches::{Demand, What};
use crate::chat::launch::{require_writable, shown_video};
use crate::music::Presence;
use crate::net::dispatch::Caller;
use crate::net::{Context, internal};

/// `start_playback`: from a text channel where the caller writes, for the
/// voice channel where this session is, if they may launch there. YouTube is
/// asked once the request is acknowledged, directly or through the music
/// program.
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
    let one = |video_id: VideoId| match media {
        PlaybackMedia::Video => Wanted::Video(video_id),
        PlaybackMedia::Music => Wanted::Music(video_id),
    };
    let wanted = match target {
        PlaybackTarget::Video { video_id } => one(video_id),
        PlaybackTarget::Message { message_id } => {
            one(shown_video(context, caller, text_channel, message_id).await?)
        }
        PlaybackTarget::Playlist { playlist_id } => Wanted::Playlist(media, playlist_id),
    };
    let place = Place {
        voice_channel,
        text_channel,
    };
    match (&wanted, context.music.presence()) {
        // Only a video does without the music program (F546).
        (Wanted::Video(_), _) | (_, Presence::Connected) => {}
        (Wanted::Music(_) | Wanted::Playlist(..), Presence::Absent) => {
            return without_music(context, caller, request_id).await;
        }
    }
    let what = What::Launch(place, wanted);
    send(context, caller, request_id, what).await
}

/// `search_playback`: only the music program searches (F517, F546).
pub(super) async fn search(
    context: &Context,
    caller: Caller,
    request_id: RequestId,
    text: PlaybackSearch,
) -> Result<(), ErrorCode> {
    match current(context).await?.state {
        FeatureState::Enabled => {}
        FeatureState::Disabled => return Err(ErrorCode::InvalidState),
    }
    match context.music.presence() {
        Presence::Connected => send(context, caller, request_id, What::Search(text)).await,
        Presence::Absent => without_music(context, caller, request_id).await,
    }
}

async fn send(
    context: &Context,
    caller: Caller,
    request_id: RequestId,
    what: What,
) -> Result<(), ErrorCode> {
    let demand = Demand {
        session: caller.session(),
        request_id,
        what,
    };
    context.launches.send(demand).await
}

/// Answers a request that needs the music program, which is not there. It does
/// not count for the rate of the member.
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
