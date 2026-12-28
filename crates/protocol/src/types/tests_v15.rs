//! Types added by version 15 (music and videos apart, long queues): their
//! bounds and their JSON form.

use serde_json::{Value, json};

use crate::types::tests_v14::{accepts, assert_json, current, current_json, title, without};
use crate::*;

mod queue;

/// F549, F564: what holds a piece of music back; only a refusal says for how
/// long.
#[test]
fn a_hold_has_this_shape() {
    let retry_in_ms = RetryDelay::new(600_000).unwrap();
    let refused = json!({"kind": "refused", "retry_in_ms": 600_000});
    assert_json(PlaybackHold::Refused { retry_in_ms }, refused.clone());
    assert_json(PlaybackHold::Lost, json!({"kind": "lost"}));
    assert_json(PlaybackHold::Ready, json!({"kind": "ready"}));
    for wrong in [
        without(&refused, "retry_in_ms"),
        json!({"kind": "refused", "retry_in_ms": 0}),
        json!({"kind": "refused", "retry_in_ms": 1_800_001}),
        json!({"kind": "paused"}),
        json!("lost"),
    ] {
        assert!(!accepts::<PlaybackHold>(wrong.clone()), "{wrong}");
    }
}

/// F539, F564: the current entry names its message and says what holds it
/// back; both are there even when there is nothing to say.
#[test]
fn the_current_entry_has_its_note_and_its_hold() {
    let held = CurrentPlayback {
        note: Some(MessageId::new(12).unwrap()),
        hold: Some(PlaybackHold::Ready),
        ..current()
    };
    let mut frame = current_json();
    frame["note"] = json!(12);
    frame["hold"] = json!({"kind": "ready"});
    assert_json(held, frame);
    for field in ["note", "hold", "clock"] {
        let absent = without(&current_json(), field);
        assert!(!accepts::<CurrentPlayback>(absent), "{field}");
    }
}

/// F564: how long to wait comes with the reason.
#[test]
fn a_refusal_of_youtube_says_when_to_try_again() {
    let retry_in_ms = RetryDelay::new(1_800_000).unwrap();
    let frame = json!({"kind": "youtube_refuses", "retry_in_ms": 1_800_000});
    assert_json(
        PlaybackFailure::YoutubeRefuses { retry_in_ms },
        frame.clone(),
    );
    let absent = without(&frame, "retry_in_ms");
    assert!(!accepts::<PlaybackFailure>(absent));
}

fn playlist(title: Option<&str>) -> PlaybackNote {
    PlaybackNote::Playlist(PlaylistNote {
        media: PlaybackMedia::Music,
        playlist_id: PlaylistId::new("PL-1_a").unwrap(),
        title: title.map(crate::types::tests_v14::title),
        added: PlaybackCount::new(100).unwrap(),
    })
}

fn playlist_json(title: Option<&str>) -> Value {
    json!({"media": "music", "playlist_id": "PL-1_a", "title": title, "added": 100})
}

/// F563: the message of a playlist, whose name can be unknown; it is never
/// taken for that of an entry.
#[test]
fn a_playlist_has_its_own_note() {
    for name in [Some("Une playlist"), None] {
        let (note, frame) = (playlist(name), playlist_json(name));
        assert_eq!(note.media(), PlaybackMedia::Music);
        assert_eq!(note.title().map(PreviewTitle::as_str), name);
        assert_json(note.clone(), frame.clone());
        for field in frame.as_object().unwrap().keys() {
            let absent = without(&frame, field);
            assert!(!accepts::<PlaybackNote>(absent), "{field}");
        }
        let mut tagged = frame;
        tagged["kind"] = json!("playback");
        assert_json(MessageContent::Playback(note.clone()), tagged.clone());
        assert_json(QuotedContent::Playback(note), tagged);
    }
    for (field, wrong) in [
        ("added", json!(0)),
        ("added", json!(201)),
        (
            "playlist_id",
            json!("https://youtube.com/playlist?list=PLa"),
        ),
        ("title", json!("a\u{202E}b")),
        ("media", json!("playlist")),
    ] {
        let mut frame = playlist_json(Some("Une playlist"));
        frame[field] = wrong;
        assert!(!accepts::<PlaybackNote>(frame.clone()), "{frame}");
    }
    let entry = PlaybackNote::Entry(EntryNote {
        media: PlaybackMedia::Video,
        video_id: VideoId::new("dQw4w9WgXcQ").unwrap(),
        title: title("Un titre"),
        outcome: PlaybackOutcome::Launched,
    });
    assert_eq!(entry.media(), PlaybackMedia::Video);
    assert_eq!(entry.title().map(PreviewTitle::as_str), Some("Un titre"));
    // The word of version 14.
    assert!(!accepts::<PlaybackOutcome>(json!("played")));
}

/// F217, F218: 50 pinned messages at most, each once.
#[test]
fn pinned_messages_are_bounded() {
    let pins = |count: u64| json!((1..=count).collect::<Vec<_>>());
    assert!(accepts::<PinnedMessages>(pins(0)) && accepts::<PinnedMessages>(pins(50)));
    assert!(!accepts::<PinnedMessages>(pins(51)));
    assert!(!accepts::<PinnedMessages>(json!([3, 3])));
    assert!(!accepts::<PinnedMessages>(json!([0])));
}
