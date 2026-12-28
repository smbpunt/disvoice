//! Requests of version 14.

use super::*;
use crate::types::tests_v14::{VIDEO, position, video};

/// The request gives this hand-written frame, and the frame reads back as
/// the request; each of its fields is required.
pub(in crate::messages) fn assert_request(request: PlaybackRequest, expected: Value) {
    let message = ClientMessage::Playback(request);
    let mut frame = expected.clone();
    frame["request_id"] = json!(1);
    let sent = ClientFrame {
        request_id: RequestId(1),
        message: message.clone(),
    };
    assert_eq!(serde_json::to_value(&sent).unwrap(), frame);
    assert_eq!(read_client(frame.clone()).unwrap(), message);
    for field in expected.as_object().unwrap().keys() {
        assert!(read_client(without(&frame, field)).is_err(), "{field}");
    }
}

fn entry_id() -> PlaybackEntryId {
    PlaybackEntryId::new(7).unwrap()
}

#[test]
fn launches() {
    for (media, name) in [
        (PlaybackMedia::Music, "music"),
        (PlaybackMedia::Video, "video"),
    ] {
        assert_request(
            PlaybackRequest::StartPlayback {
                text_channel_id: channel(3),
                media,
                target: PlaybackTarget::Video {
                    video_id: video(VIDEO),
                },
            },
            json!({"type": "start_playback", "text_channel_id": 3, "media": name,
                   "target": {"kind": "video", "video_id": VIDEO}}),
        );
    }
    assert_request(
        PlaybackRequest::SearchPlayback {
            text: PlaybackSearch::new("une chanson").unwrap(),
        },
        json!({"type": "search_playback", "text": "une chanson"}),
    );
}

#[test]
fn controls() {
    assert_request(
        PlaybackRequest::ControlPlayback {
            entry_id: entry_id(),
            action: PlaybackAction::Pause {
                position_ms: position(61_000),
            },
        },
        json!({"type": "control_playback", "entry_id": 7,
               "action": {"kind": "pause", "position_ms": 61_000}}),
    );
    let channel_id = channel(2);
    for (media, name) in [
        (PlaybackMedia::Music, "music"),
        (PlaybackMedia::Video, "video"),
    ] {
        assert_request(
            PlaybackRequest::ClearPlaybackQueue { channel_id, media },
            json!({"type": "clear_playback_queue", "channel_id": 2, "media": name}),
        );
        assert_request(
            PlaybackRequest::StopPlayback { channel_id, media },
            json!({"type": "stop_playback", "channel_id": 2, "media": name}),
        );
    }
    assert_request(
        PlaybackRequest::FetchPlayback { channel_id },
        json!({"type": "fetch_playback", "channel_id": 2}),
    );
}

#[test]
fn players() {
    let entry_id = entry_id();
    assert_request(
        PlaybackRequest::WatchPlayback { entry_id },
        json!({"type": "watch_playback", "entry_id": 7}),
    );
    assert_request(
        PlaybackRequest::UnwatchPlayback { entry_id },
        json!({"type": "unwatch_playback", "entry_id": 7}),
    );
    assert_request(
        PlaybackRequest::ReportPlayback {
            entry_id,
            report: PlaybackReport::Blocked,
        },
        json!({"type": "report_playback", "entry_id": 7, "report": {"kind": "blocked"}}),
    );
}

#[test]
fn settings() {
    assert_request(
        PlaybackRequest::SetChannelPlayback {
            channel_id: channel(2),
            policy: PlaybackPolicy::Nobody,
        },
        json!({"type": "set_channel_playback", "channel_id": 2, "policy": "nobody"}),
    );
    for (state, name) in [
        (FeatureState::Enabled, "enabled"),
        (FeatureState::Disabled, "disabled"),
    ] {
        assert_request(
            PlaybackRequest::SetPlaybackEnabled { state },
            json!({"type": "set_playback_enabled", "state": name}),
        );
    }
    assert_request(
        PlaybackRequest::GetPlaybackStatus,
        json!({"type": "get_playback_status"}),
    );
}

/// A value out of its bounds refuses the frame: nothing is brought back
/// into range.
#[test]
fn hostile_requests_are_refused() {
    let entry = |action: Value| json!({"request_id": 1, "type": "control_playback", "entry_id": 7, "action": action});
    assert!(read_client(entry(json!({"kind": "skip"}))).is_ok());
    let start = |target: Value| {
        json!({"request_id": 1, "type": "start_playback", "text_channel_id": 3,
               "media": "video", "target": target})
    };
    for frame in [
        entry(json!({"kind": "seek", "position_ms": MAX_PLAYBACK_MS + 1})),
        entry(json!({"kind": "set_speed", "speed": "3"})),
        entry(json!("skip")),
        start(json!({"kind": "video", "video_id": "https://youtu.be/dQw4w9WgXcQ"})),
        start(json!({"kind": "playlist", "playlist_id": "a".repeat(65)})),
        start(json!("dQw4w9WgXcQ")),
        json!({"request_id": 1, "type": "search_playback", "text": "a".repeat(101)}),
        // Version 14: a volume for everyone (F526).
        json!({"request_id": 1, "type": "set_playback_volume", "channel_id": 2, "volume": 40}),
        json!({"request_id": 1, "type": "stop_playback", "channel_id": 0, "media": "music"}),
        json!({"request_id": 1, "type": "stop_playback", "channel_id": 2, "media": "all"}),
        json!({"request_id": 1, "type": "set_playback_enabled", "state": true}),
        json!({"request_id": 1, "type": "play", "text": "/play a"}),
        // A message of the music program is no request of a member.
        json!({"request_id": 1, "type": "accepted"}),
        json!({"request_id": 1, "type": "status", "state": "ready", "yt_dlp": "2026.12.20"}),
    ] {
        assert!(read_client(frame.clone()).is_err(), "{frame:.120}");
    }
}
