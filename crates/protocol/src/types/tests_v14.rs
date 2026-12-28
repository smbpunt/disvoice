//! Types added by version 14 (music and videos): their bounds and their
//! JSON form.

use serde_json::{Value, json};

use crate::*;

mod control;
mod notes;
mod opus;
mod youtube;

/// Identifier of a video of the tests, which starts like an option.
pub(crate) const VIDEO: &str = "-dQw4w9WgX_";

pub(crate) fn video(id: &str) -> VideoId {
    VideoId::new(id).unwrap()
}

pub(crate) fn title(text: &str) -> PreviewTitle {
    PreviewTitle::new(text).unwrap()
}

pub(crate) fn duration(ms: u64) -> PlaybackDuration {
    PlaybackDuration::new(ms).unwrap()
}

pub(crate) fn position(ms: u64) -> PlaybackPosition {
    PlaybackPosition::new(ms).unwrap()
}

/// Entry `id`, launched by alice; its duration is not known.
pub(crate) fn entry(id: u64) -> PlaybackEntry {
    PlaybackEntry {
        entry_id: PlaybackEntryId::new(id).unwrap(),
        video_id: video(VIDEO),
        title: title("Un titre"),
        requester: PlaybackRequester {
            user_id: UserId::new(1).unwrap(),
            nickname: Nickname::new("alice").unwrap(),
        },
        duration_ms: None,
    }
}

/// The frame of `entry`.
pub(crate) fn entry_json(id: u64) -> Value {
    json!({"entry_id": id, "video_id": VIDEO, "title": "Un titre",
           "requester": {"user_id": 1, "nickname": "alice"}, "duration_ms": null})
}

/// Entry 7, playing at 61 s of 212 s, at 1.25.
pub(crate) fn current() -> CurrentPlayback {
    CurrentPlayback {
        entry: PlaybackEntry {
            duration_ms: Some(duration(212_000)),
            ..entry(7)
        },
        clock: PlaybackClock {
            state: PlaybackState::Playing,
            position_ms: position(61_000),
            speed: PlaybackSpeed::Faster,
        },
        note: None,
        hold: None,
    }
}

/// The frame of `current`.
pub(crate) fn current_json() -> Value {
    let mut frame = entry_json(7);
    frame["duration_ms"] = json!(212_000);
    frame["clock"] = json!({"state": "playing", "position_ms": 61_000, "speed": "1.25"});
    frame["note"] = Value::Null;
    frame["hold"] = Value::Null;
    frame
}

/// The value gives this hand-written JSON, which reads back as the value.
pub(crate) fn assert_json<T>(value: T, expected: Value)
where
    T: serde::Serialize + serde::de::DeserializeOwned + PartialEq + std::fmt::Debug,
{
    assert_eq!(serde_json::to_value(&value).unwrap(), expected);
    assert_eq!(serde_json::from_value::<T>(expected).unwrap(), value);
}

pub(crate) fn accepts<T: serde::de::DeserializeOwned>(value: Value) -> bool {
    serde_json::from_value::<T>(value).is_ok()
}

/// `frame` without this field.
pub(crate) fn without(frame: &Value, field: &str) -> Value {
    let mut frame = frame.clone();
    let removed = frame.as_object_mut().unwrap().remove(field);
    assert!(removed.is_some(), "{field} is not in {frame}");
    frame
}

/// Every bound of a number: at construction and at reading, nothing is
/// rounded nor brought back into range.
fn assert_range<R: RangeRule>(min: u64, max: u64) {
    let accepted = |value: u64| {
        let built = BoundedInt::<R>::new(value).is_ok();
        assert_eq!(accepts::<BoundedInt<R>>(json!(value)), built, "{value}");
        built
    };
    assert!(accepted(min) && accepted(max), "{}", R::FIELD);
    assert!(!accepted(max + 1) && !accepted(u64::MAX), "{}", R::FIELD);
    if let Some(below) = min.checked_sub(1) {
        assert!(!accepted(below), "{}", R::FIELD);
    }
    for wrong in [json!(-1), json!(min as f64 + 0.5), json!(max.to_string())] {
        assert!(!accepts::<BoundedInt<R>>(wrong.clone()), "{wrong}");
    }
    assert!(!accepts::<BoundedInt<R>>(Value::Null), "{}", R::FIELD);
}

#[test]
fn numbers_are_bounded() {
    let twelve_hours = 12 * 60 * 60 * 1000;
    assert_range::<PlaybackPositionRule>(0, twelve_hours);
    assert_range::<PlaybackDurationRule>(1, twelve_hours);
    assert_range::<PlaybackCountRule>(1, 200);
    assert_range::<QueuePlaceRule>(0, 199);
    assert_range::<RetryDelayRule>(1, 30 * 60 * 1000);
    assert!(accepts::<PlaybackEntryId>(json!(1)));
    assert!(!accepts::<PlaybackEntryId>(json!(0)));
}

#[test]
fn enumerations_have_these_names() {
    assert_json(PlaybackMedia::Music, json!("music"));
    assert_json(PlaybackMedia::Video, json!("video"));
    assert_json(PlaybackPolicy::Everyone, json!("everyone"));
    assert_json(PlaybackPolicy::Admins, json!("admins"));
    assert_json(PlaybackPolicy::Nobody, json!("nobody"));
    assert_eq!(PlaybackPolicy::default(), PlaybackPolicy::Everyone, "F541");
    assert_json(PlaybackState::Waiting, json!("waiting"));
    assert_json(PlaybackState::Loading, json!("loading"));
    assert_json(PlaybackState::Paused, json!("paused"));
    assert_json(PlaybackState::Playing, json!("playing"));
    assert!(!accepts::<PlaybackMedia>(json!("audio")));
    assert!(!accepts::<PlaybackPolicy>(json!("members")));
    assert!(!accepts::<PlaybackState>(json!("stopped")));
}

/// F523: four speeds and no other, never a number.
#[test]
fn a_speed_is_one_of_four() {
    let names = ["1", "1.25", "1.5", "2"];
    let percents = [100, 125, 150, 200];
    for ((speed, name), percent) in PlaybackSpeed::ALL.into_iter().zip(names).zip(percents) {
        assert_json(speed, json!(name));
        assert_eq!(speed.percent(), percent);
    }
    assert_eq!(PlaybackSpeed::default(), PlaybackSpeed::Normal);
    for wrong in [
        json!("0.5"),
        json!("1.75"),
        json!("4"),
        json!("1.0"),
        json!(""),
        json!(1),
        json!(1.25),
    ] {
        assert!(!accepts::<PlaybackSpeed>(wrong.clone()), "{wrong}");
    }
}

/// F534: one form for the four states; all keep the position and the speed.
#[test]
fn a_clock_has_this_shape() {
    for (state, name) in [
        (PlaybackState::Waiting, "waiting"),
        (PlaybackState::Loading, "loading"),
        (PlaybackState::Paused, "paused"),
        (PlaybackState::Playing, "playing"),
    ] {
        let clock = PlaybackClock {
            state,
            position_ms: position(1_500),
            speed: PlaybackSpeed::Double,
        };
        let frame = json!({"state": name, "position_ms": 1_500, "speed": "2"});
        assert_json(clock, frame.clone());
        for field in ["state", "position_ms", "speed"] {
            assert!(!accepts::<PlaybackClock>(without(&frame, field)), "{field}");
        }
    }
}

#[test]
fn entries_have_this_shape() {
    assert_json(entry(7), entry_json(7));
    assert_json(current(), current_json());
    assert_json(
        ChannelPlayback {
            channel_id: ChannelId::new(2).unwrap(),
            media: PlaybackMedia::Video,
            current: current(),
        },
        json!({"channel_id": 2, "media": "video", "current": current_json()}),
    );
    // Even `duration_ms`, which can be `null`, must be there.
    let frame = entry_json(7);
    for field in frame.as_object().unwrap().keys() {
        assert!(!accepts::<PlaybackEntry>(without(&frame, field)), "{field}");
    }
    assert!(!accepts::<CurrentPlayback>(frame));
}

#[test]
fn hostile_entries_are_refused() {
    for (field, wrong) in [
        ("entry_id", json!(0)),
        ("video_id", json!("https://a.fr")),
        ("title", json!("")),
        ("title", json!("a\u{202E}b")),
        ("title", json!("a".repeat(151))),
        ("requester", json!({"user_id": 0, "nickname": "alice"})),
        ("requester", json!({"user_id": 1})),
        ("duration_ms", json!(0)),
        ("duration_ms", json!(43_200_001)),
    ] {
        let mut frame = entry_json(7);
        frame[field] = wrong;
        assert!(!accepts::<PlaybackEntry>(frame.clone()), "{frame}");
    }
}

/// F519: 200 entries with the current one, so 199 that wait, each once.
#[test]
fn a_queue_is_bounded() {
    let queue = |count: u64| PlaybackQueue::new((1..=count).map(entry).collect());
    assert!(queue(0).is_ok() && queue(199).is_ok());
    assert!(queue(200).is_err());
    assert!(PlaybackQueue::new(vec![entry(1), entry(2), entry(1)]).is_err());
    let written = |count: u64| json!((1..=count).map(entry_json).collect::<Vec<_>>());
    assert_json(queue(3).unwrap(), written(3));
    assert!(!accepts::<PlaybackQueue>(written(200)));
    assert!(!accepts::<PlaybackQueue>(json!([
        entry_json(1),
        entry_json(1)
    ])));
}
