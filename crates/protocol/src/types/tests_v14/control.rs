//! What a client asks about a playback.

use super::*;

#[test]
fn targets_have_these_shapes() {
    assert_json(
        PlaybackTarget::Video {
            video_id: video(VIDEO),
        },
        json!({"kind": "video", "video_id": VIDEO}),
    );
    assert_json(
        PlaybackTarget::Playlist {
            playlist_id: PlaylistId::new("PL-1_a").unwrap(),
        },
        json!({"kind": "playlist", "playlist_id": "PL-1_a"}),
    );
    assert_json(
        PlaybackTarget::Message {
            message_id: MessageId::new(9).unwrap(),
        },
        json!({"kind": "message", "message_id": 9}),
    );
    for wrong in [
        json!({"kind": "video", "video_id": "https://youtu.be/dQw4w9WgXcQ"}),
        json!({"kind": "video", "playlist_id": "PL"}),
        json!({"kind": "playlist", "playlist_id": ""}),
        json!({"kind": "message", "message_id": 0}),
        json!({"kind": "link", "url": "https://youtu.be/dQw4w9WgXcQ"}),
        json!({"video_id": VIDEO}),
    ] {
        assert!(!accepts::<PlaybackTarget>(wrong.clone()), "{wrong}");
    }
}

/// F523: a gesture on the player and a button have the same form, with the
/// position of whoever makes it.
#[test]
fn actions_have_these_shapes() {
    let at = position(61_250);
    for (action, kind) in [
        (PlaybackAction::Pause { position_ms: at }, "pause"),
        (PlaybackAction::Resume { position_ms: at }, "resume"),
        (PlaybackAction::Seek { position_ms: at }, "seek"),
    ] {
        assert_json(action, json!({"kind": kind, "position_ms": 61_250}));
        assert!(!accepts::<PlaybackAction>(json!({"kind": kind})), "{kind}");
        for wrong in [json!(-1), json!(43_200_001), Value::Null] {
            let frame = json!({"kind": kind, "position_ms": wrong});
            assert!(!accepts::<PlaybackAction>(frame.clone()), "{frame}");
        }
    }
    assert_json(PlaybackAction::Skip, json!({"kind": "skip"}));
    assert_json(PlaybackAction::Remove, json!({"kind": "remove"}));
    assert_json(
        PlaybackAction::SetSpeed {
            speed: PlaybackSpeed::Fast,
        },
        json!({"kind": "set_speed", "speed": "1.5"}),
    );
    assert!(!accepts::<PlaybackAction>(json!({"kind": "set_speed"})));
    assert!(!accepts::<PlaybackAction>(json!({"kind": "stop"})));
}

/// F534: `playing` says where the player is, not only that it plays.
#[test]
fn reports_have_these_shapes() {
    let playing = json!({"kind": "playing", "duration_ms": 212_000, "position_ms": 1_040});
    assert_json(
        PlaybackReport::Playing {
            duration_ms: duration(212_000),
            position_ms: position(1_040),
        },
        playing.clone(),
    );
    for field in ["duration_ms", "position_ms"] {
        assert!(!accepts::<PlaybackReport>(without(&playing, field)));
    }
    assert_json(PlaybackReport::Blocked, json!({"kind": "blocked"}));
    assert_json(PlaybackReport::Live, json!({"kind": "live"}));
    assert!(!accepts::<PlaybackReport>(json!({"kind": "paused"})));
}

/// F517: a search is a title, of 100 characters at most.
#[test]
fn a_search_is_bounded() {
    for (text, accepted) in [
        ("a".to_owned(), true),
        ("été 🎵 --exec".to_owned(), true),
        ("é".repeat(100), true),
        ("é".repeat(101), false),
        (String::new(), false),
        ("   ".to_owned(), false),
        (" a".to_owned(), false),
        ("a\nb".to_owned(), false),
        ("a\0".to_owned(), false),
        ("a\u{202E}b".to_owned(), false),
    ] {
        assert_eq!(PlaybackSearch::new(&*text).is_ok(), accepted, "{text:?}");
        assert_eq!(accepts::<PlaybackSearch>(json!(text)), accepted, "{text:?}");
    }
}

#[test]
fn results_are_bounded() {
    let result = || PlaybackResult {
        video_id: video(VIDEO),
        title: title("Un titre"),
        channel: PreviewLabel::new("Une chaîne").unwrap(),
        duration_ms: duration(212_000),
    };
    let frame = json!({"video_id": VIDEO, "title": "Un titre", "channel": "Une chaîne",
                       "duration_ms": 212_000});
    assert_json(result(), frame.clone());
    for field in frame.as_object().unwrap().keys() {
        let absent = without(&frame, field);
        assert!(!accepts::<PlaybackResult>(absent), "{field}");
    }
    assert!(PlaybackResults::new((0..5).map(|_| result()).collect()).is_ok());
    assert!(PlaybackResults::new((0..6).map(|_| result()).collect()).is_err());
    assert!(accepts::<PlaybackResults>(json!([])));
    assert!(!accepts::<PlaybackResults>(json!(vec![frame; 6])));
}

/// F520: one name per reason.
#[test]
fn failures_have_these_names() {
    for (failure, name) in [
        (PlaybackFailure::MusicNotInstalled, "music_not_installed"),
        (PlaybackFailure::MusicUnavailable, "music_unavailable"),
        (PlaybackFailure::NotFound, "not_found"),
        (PlaybackFailure::NotPlayable, "not_playable"),
        (PlaybackFailure::Live, "live"),
        (PlaybackFailure::AdultsOnly, "adults_only"),
        (PlaybackFailure::TooLong, "too_long"),
        (PlaybackFailure::QueueFull, "queue_full"),
        (PlaybackFailure::RateLimited, "rate_limited"),
        (PlaybackFailure::YoutubeUnavailable, "youtube_unavailable"),
        (PlaybackFailure::NoLongerAllowed, "no_longer_allowed"),
    ] {
        assert_json(failure, json!({"kind": name}));
    }
    assert_json(PlaybackStopReason::MusicLost, json!("music_lost"));
    assert!(!accepts::<PlaybackFailure>(json!({"kind": "forbidden"})));
}
