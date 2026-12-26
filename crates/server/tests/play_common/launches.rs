//! Launches and searches: acknowledged or refused at once, then answered.

use std::sync::atomic::{AtomicU32, Ordering};

use disvoice_protocol::{
    ChannelId, ClientMessage, ErrorCode, PlaybackEvent, PlaybackFailure, PlaybackMedia,
    PlaybackRequest, PlaybackTarget, ServerMessage,
};

use super::playback_events;
use crate::files_common::Session;

/// Why a launch did not succeed: before or after its `ack`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    /// Refused at once.
    Error(ErrorCode),
    /// Acknowledged, then failed.
    Failed(PlaybackFailure),
}

/// The place of what was launched, or why it was not.
pub type Launched = Result<u64, Refused>;

/// `start_playback` of a video, from this text channel.
pub fn video(text_channel_id: ChannelId, target: PlaybackTarget) -> PlaybackRequest {
    PlaybackRequest::StartPlayback {
        text_channel_id,
        media: PlaybackMedia::Video,
        target,
    }
}

/// Sends a request answered after its `ack`, without waiting; its number.
pub async fn send(session: &mut Session, request: PlaybackRequest) -> u32 {
    static REQUESTS: AtomicU32 = AtomicU32::new(5_000_000);
    let id = REQUESTS.fetch_add(1, Ordering::SeqCst);
    let request = ClientMessage::Playback(request);
    session.raw.send(id, request).await;
    id
}

/// `ack` or refusal of request `id`; with what came before.
pub async fn acked(session: &mut Session, id: u32) -> (Result<(), ErrorCode>, Vec<ServerMessage>) {
    let mut before = Vec::new();
    loop {
        match session.next().await {
            ServerMessage::Ack { request_id } if request_id.0 == id => return (Ok(()), before),
            ServerMessage::Error {
                request_id: Some(request_id),
                error,
            } if request_id.0 == id => return (Err(error), before),
            other => before.push(other),
        }
    }
}

/// What the launch or the search `id`, already acknowledged, became; with
/// what came before.
pub async fn outcome(
    session: &mut Session,
    id: u32,
) -> (Result<u64, PlaybackFailure>, Vec<ServerMessage>) {
    let mut before = Vec::new();
    loop {
        match session.next().await {
            ServerMessage::Playback(PlaybackEvent::PlaybackQueued {
                request_id,
                position,
                added,
                requested,
            }) if request_id.0 == id => {
                assert_eq!((added.get(), requested), (1, 1));
                return (Ok(position.get()), before);
            }
            ServerMessage::Playback(PlaybackEvent::PlaybackFailed { request_id, reason })
                if request_id.0 == id =>
            {
                return (Err(reason), before);
            }
            other => before.push(other),
        }
    }
}

/// Sends a launch or a search and waits for its answer; with what came before.
pub async fn launch(
    session: &mut Session,
    request: PlaybackRequest,
) -> (Launched, Vec<ServerMessage>) {
    let id = send(session, request).await;
    let (ack, mut told) = acked(session, id).await;
    // Never before the `ack`.
    assert_eq!(answers(&told), 0, "{told:?}");
    if let Err(error) = ack {
        return (Err(Refused::Error(error)), told);
    }
    let (became, before) = outcome(session, id).await;
    told.extend(before);
    (became.map_err(Refused::Failed), told)
}

/// Answers to launches or searches among these messages.
pub fn answers(messages: &[ServerMessage]) -> usize {
    let events = playback_events(messages).into_iter();
    let answers = events.filter(|event| {
        matches!(
            event,
            PlaybackEvent::PlaybackQueued { .. } | PlaybackEvent::PlaybackFailed { .. }
        )
    });
    answers.count()
}
