//! Messages of the server of version 14.

use super::*;
use crate::companion::{CompanionFault, CompanionVersion};
use crate::types::tests_v14::{
    VIDEO, accepts, current, current_json, duration, entry, entry_json, title, video,
};

/// The message gives this hand-written frame, which reads back as the
/// message; each of its fields is required.
pub(in crate::messages) fn assert_event(event: PlaybackEvent, expected: Value) {
    assert_json(ServerMessage::Playback(event), expected.clone());
    for field in expected.as_object().unwrap().keys() {
        assert!(read_server(without(&expected, field)).is_err(), "{field}");
    }
}

#[test]
fn what_a_channel_plays() {
    for (current, written) in [(Some(current()), current_json()), (None, Value::Null)] {
        assert_event(
            PlaybackEvent::PlaybackChanged {
                channel_id: channel(2),
                media: PlaybackMedia::Video,
                current,
            },
            json!({"type": "playback_changed", "channel_id": 2, "media": "video",
                   "current": written}),
        );
    }
    assert_event(
        PlaybackEvent::PlaybackQueueChanged {
            channel_id: channel(2),
            media: PlaybackMedia::Video,
            change: PlaybackQueueChange::Replaced {
                entries: PlaybackPage::new(vec![entry(8), entry(9)]).unwrap(),
            },
        },
        json!({"type": "playback_queue_changed", "channel_id": 2, "media": "video",
               "change": {"kind": "replaced", "entries": [entry_json(8), entry_json(9)]}}),
    );
    assert_event(
        PlaybackEvent::PlaybackStopped {
            channel_id: channel(2),
            reason: PlaybackStopReason::MusicLost,
            removed: PlaybackCount::new(3).unwrap(),
        },
        json!({"type": "playback_stopped", "channel_id": 2, "reason": "music_lost",
               "removed": 3}),
    );
}

#[test]
fn answers_to_the_requester() {
    let request_id = RequestId(4);
    assert_event(
        PlaybackEvent::PlaybackQueued {
            request_id,
            position: QueuePlace::new(0).unwrap(),
            added: PlaybackCount::new(48).unwrap(),
            requested: 5_000,
        },
        json!({"type": "playback_queued", "request_id": 4, "position": 0, "added": 48,
               "requested": 5_000}),
    );
    assert_event(
        PlaybackEvent::PlaybackFailed {
            request_id,
            reason: PlaybackFailure::MusicNotInstalled,
        },
        json!({"type": "playback_failed", "request_id": 4, "reason": {"kind": "music_not_installed"}}),
    );
    let result = PlaybackResult {
        video_id: video(VIDEO),
        title: title("Un titre"),
        channel: PreviewLabel::new("Une chaîne").unwrap(),
        duration_ms: duration(1),
    };
    for (results, written) in [
        (
            vec![result],
            json!([{"video_id": VIDEO, "title": "Un titre", "channel": "Une chaîne",
                    "duration_ms": 1}]),
        ),
        (Vec::new(), json!([])),
    ] {
        assert_event(
            PlaybackEvent::PlaybackSearchResults {
                request_id,
                results: PlaybackResults::new(results).unwrap(),
            },
            json!({"type": "playback_search_results", "request_id": 4, "results": written}),
        );
    }
}

/// F546: the state of the music program, for the admins.
#[test]
fn the_state_of_the_music() {
    let version = |text: &str| CompanionVersion::new(text).unwrap();
    let ready = json!({"state": "ready", "version": "0.14.0", "yt_dlp": "2026.12.20"});
    let degraded = |yt_dlp: Value| {
        json!({"state": "degraded", "version": "0.14.0", "yt_dlp": yt_dlp,
               "reason": {"kind": "extractor_broken"}})
    };
    for (companion, written) in [
        (
            CompanionState::NotConfigured,
            json!({"state": "not_configured"}),
        ),
        (CompanionState::Absent, json!({"state": "absent"})),
        (
            CompanionState::Ready {
                version: version("0.14.0"),
                yt_dlp: version("2026.12.20"),
            },
            ready.clone(),
        ),
        (
            CompanionState::Degraded {
                version: version("0.14.0"),
                yt_dlp: Some(version("2026.12.20")),
                reason: CompanionFault::ExtractorBroken,
            },
            degraded(json!("2026.12.20")),
        ),
        (
            CompanionState::Degraded {
                version: version("0.14.0"),
                yt_dlp: None,
                reason: CompanionFault::ExtractorBroken,
            },
            degraded(Value::Null),
        ),
    ] {
        assert_event(
            PlaybackEvent::PlaybackStatus {
                state: FeatureState::Disabled,
                companion,
            },
            json!({"type": "playback_status", "state": "disabled", "companion": written}),
        );
    }
    for frame in [ready, degraded(Value::Null)] {
        for field in frame.as_object().unwrap().keys() {
            let absent = without(&frame, field);
            assert!(!accepts::<CompanionState>(absent), "{field}");
        }
    }
}
