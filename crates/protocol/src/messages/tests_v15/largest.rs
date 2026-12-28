//! The heaviest frame of each message on the music and the videos, in both
//! connections, fits in a WebSocket frame. The heaviest `history` page is in
//! `tests_v8/largest.rs`.

use super::*;
use crate::companion::{
    BlockLength, CompanionAuth, CompanionFailure, CompanionFault, CompanionHealth,
    CompanionRefusal, CompanionVersion, FoundVideo, FoundVideos, FromCompanion, ListedVideo,
    ListedVideos, MusicFrameIndex, SourceText, StreamId, ToCompanion,
};
use crate::types::tests_v14::{duration, position, video};

mod companion;

/// Text of `count` four-byte characters: what JSON writes the longest among
/// those a title accepts.
fn wide(count: usize) -> String {
    "😀".repeat(count)
}

/// The largest identifiers, all different.
fn largest_id<M>(rank: usize) -> Id<M> {
    Id::new(u64::MAX - rank as u64).unwrap()
}

fn longest_title() -> PreviewTitle {
    PreviewTitle::new(wide(MAX_PREVIEW_TITLE_CHARS)).unwrap()
}

fn longest_version() -> CompanionVersion {
    CompanionVersion::new("9".repeat(MAX_COMPANION_VERSION_CHARS)).unwrap()
}

fn longest_playlist() -> PlaylistId {
    PlaylistId::new("P".repeat(MAX_PLAYLIST_ID_CHARS)).unwrap()
}

fn longest_wait() -> RetryDelay {
    RetryDelay::new(MAX_YOUTUBE_WAIT_MS).unwrap()
}

/// Checks that each message fits, and that `rank`, a `match` on the kinds of
/// message, finds `kinds` of them: none is forgotten.
fn assert_all_fit<T: serde::Serialize + std::fmt::Debug>(
    messages: &[T],
    kinds: usize,
    rank: impl Fn(&T) -> usize,
) {
    let mut seen = vec![false; kinds];
    for message in messages {
        seen[rank(message)] = true;
        let size = serde_json::to_string(message).unwrap().len();
        assert!(size <= MAX_FRAME_BYTES, "{size} bytes: {message:.200?}");
    }
    assert_eq!(seen, vec![true; kinds], "a kind of message is missing");
}

fn longest_entry(rank: usize) -> PlaybackEntry {
    PlaybackEntry {
        entry_id: largest_id(rank),
        video_id: video("dQw4w9WgXcQ"),
        title: longest_title(),
        requester: PlaybackRequester {
            user_id: largest_id(0),
            nickname: Nickname::new(wide(MAX_NICKNAME_CHARS)).unwrap(),
        },
        duration_ms: Some(duration(MAX_PLAYBACK_MS)),
    }
}

fn longest_current() -> CurrentPlayback {
    CurrentPlayback {
        entry: longest_entry(0),
        clock: PlaybackClock {
            state: PlaybackState::Playing,
            position_ms: position(MAX_PLAYBACK_MS),
            speed: PlaybackSpeed::Faster,
        },
        note: Some(largest_id(0)),
        hold: Some(PlaybackHold::Refused {
            retry_in_ms: longest_wait(),
        }),
    }
}

fn largest_changes() -> [PlaybackQueueChange; 4] {
    let entries = PlaybackPage::new((0..PLAYBACK_PAGE_SIZE).map(longest_entry).collect()).unwrap();
    let entry_ids = (0..PLAYBACK_PAGE_SIZE).map(largest_id).collect();
    [
        PlaybackQueueChange::Replaced {
            entries: entries.clone(),
        },
        PlaybackQueueChange::Added { entries },
        PlaybackQueueChange::Removed {
            entry_ids: RemovedEntries::new(entry_ids).unwrap(),
        },
        PlaybackQueueChange::Moved {
            entry_id: largest_id(0),
            before: Some(largest_id(1)),
        },
    ]
}

/// The other events; those of the queue are in `largest_changes`.
fn largest_events() -> Vec<PlaybackEvent> {
    let request_id = RequestId(u32::MAX);
    let result = PlaybackResult {
        video_id: video("dQw4w9WgXcQ"),
        title: longest_title(),
        channel: PreviewLabel::new(wide(MAX_PREVIEW_LABEL_CHARS)).unwrap(),
        duration_ms: duration(MAX_PLAYBACK_MS),
    };
    vec![
        PlaybackEvent::PlaybackChanged {
            channel_id: largest_id(0),
            media: PlaybackMedia::Music,
            current: Some(longest_current()),
        },
        PlaybackEvent::PlaybackStopped {
            channel_id: largest_id(0),
            reason: PlaybackStopReason::MusicLost,
            removed: PlaybackCount::new(200).unwrap(),
        },
        PlaybackEvent::PlaybackQueued {
            request_id,
            position: QueuePlace::new(199).unwrap(),
            added: PlaybackCount::new(200).unwrap(),
            requested: u32::MAX,
        },
        PlaybackEvent::PlaybackFailed {
            request_id,
            reason: PlaybackFailure::YoutubeRefuses {
                retry_in_ms: longest_wait(),
            },
        },
        PlaybackEvent::PlaybackSearchResults {
            request_id,
            results: PlaybackResults::new(vec![result; PLAYBACK_SEARCH_RESULTS]).unwrap(),
        },
        PlaybackEvent::PlaybackStatus {
            state: FeatureState::Disabled,
            companion: CompanionState::Degraded {
                version: longest_version(),
                yt_dlp: Some(longest_version()),
                reason: CompanionFault::YoutubeRefuses {
                    retry_in_ms: longest_wait(),
                },
            },
        },
    ]
}

/// F514, F519, F526: every message of the server on the playbacks, the queue
/// with 50 entries whose titles and nicknames are the longest.
#[test]
fn the_messages_of_the_server_fit_in_a_frame() {
    let queues = largest_changes().map(|change| PlaybackEvent::PlaybackQueueChanged {
        channel_id: largest_id(0),
        media: PlaybackMedia::Music,
        change,
    });
    let page = serde_json::to_string(&queues[0]).unwrap().len();
    assert!(page > MAX_FRAME_BYTES / 2, "{page} bytes: not the heaviest");
    let events = largest_events().into_iter().chain(queues);
    let messages: Vec<_> = events.map(ServerMessage::Playback).collect();
    assert_all_fit(&messages, 7, |message| {
        let ServerMessage::Playback(event) = message else {
            panic!("{message:?}");
        };
        match event {
            PlaybackEvent::PlaybackChanged { .. } => 0,
            PlaybackEvent::PlaybackQueueChanged { .. } => 1,
            PlaybackEvent::PlaybackStopped { .. } => 2,
            PlaybackEvent::PlaybackQueued { .. } => 3,
            PlaybackEvent::PlaybackFailed { .. } => 4,
            PlaybackEvent::PlaybackSearchResults { .. } => 5,
            PlaybackEvent::PlaybackStatus { .. } => 6,
        }
    });
}

/// Every request of a client on the playbacks.
fn largest_requests() -> Vec<PlaybackRequest> {
    let (channel_id, entry_id) = (largest_id(0), largest_id(0));
    let media = PlaybackMedia::Music;
    let position_ms = position(MAX_PLAYBACK_MS);
    vec![
        PlaybackRequest::StartPlayback {
            text_channel_id: channel_id,
            media,
            target: PlaybackTarget::Playlist {
                playlist_id: longest_playlist(),
            },
        },
        PlaybackRequest::SearchPlayback {
            text: PlaybackSearch::new(wide(MAX_PLAYBACK_SEARCH_CHARS)).unwrap(),
        },
        PlaybackRequest::ControlPlayback {
            entry_id,
            action: PlaybackAction::Resume { position_ms },
        },
        PlaybackRequest::MovePlaybackEntry {
            entry_id,
            before: Some(largest_id(1)),
        },
        PlaybackRequest::ClearPlaybackQueue { channel_id, media },
        PlaybackRequest::StopPlayback { channel_id, media },
        PlaybackRequest::WatchPlayback { entry_id },
        PlaybackRequest::UnwatchPlayback { entry_id },
        PlaybackRequest::ReportPlayback {
            entry_id,
            report: PlaybackReport::Playing {
                duration_ms: duration(MAX_PLAYBACK_MS),
                position_ms,
            },
        },
        PlaybackRequest::FetchPlayback { channel_id },
        PlaybackRequest::SetChannelPlayback {
            channel_id,
            policy: PlaybackPolicy::Everyone,
        },
        PlaybackRequest::SetPlaybackEnabled {
            state: FeatureState::Disabled,
        },
        PlaybackRequest::GetPlaybackStatus,
    ]
}

#[test]
fn the_requests_of_a_client_fit_in_a_frame() {
    let request_id = RequestId(u32::MAX);
    let frame = |request| ClientFrame {
        request_id,
        message: ClientMessage::Playback(request),
    };
    let frames: Vec<_> = largest_requests().into_iter().map(frame).collect();
    assert_all_fit(&frames, 13, |frame| {
        let ClientMessage::Playback(request) = &frame.message else {
            panic!("{frame:?}");
        };
        match request {
            PlaybackRequest::StartPlayback { .. } => 0,
            PlaybackRequest::SearchPlayback { .. } => 1,
            PlaybackRequest::ControlPlayback { .. } => 2,
            PlaybackRequest::MovePlaybackEntry { .. } => 3,
            PlaybackRequest::ClearPlaybackQueue { .. } => 4,
            PlaybackRequest::StopPlayback { .. } => 5,
            PlaybackRequest::WatchPlayback { .. } => 6,
            PlaybackRequest::UnwatchPlayback { .. } => 7,
            PlaybackRequest::ReportPlayback { .. } => 8,
            PlaybackRequest::FetchPlayback { .. } => 9,
            PlaybackRequest::SetChannelPlayback { .. } => 10,
            PlaybackRequest::SetPlaybackEnabled { .. } => 11,
            PlaybackRequest::GetPlaybackStatus => 12,
        }
    });
}

/// The 16 playbacks of a snapshot (F526) take less than a third of a frame:
/// the rest is for the channels, the users and the presences.
#[test]
fn the_playbacks_of_a_snapshot_leave_room_for_the_rest() {
    let playbacks: Vec<_> = (0..16)
        .map(|rank| ChannelPlayback {
            channel_id: largest_id(rank),
            media: PlaybackMedia::Music,
            current: longest_current(),
        })
        .collect();
    let size = serde_json::to_string(&playbacks).unwrap().len();
    assert!(size < MAX_FRAME_BYTES / 3, "{size} bytes");
}
