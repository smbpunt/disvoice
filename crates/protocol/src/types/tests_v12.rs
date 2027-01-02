//! Bounds of the types added by version 12.

use serde_json::{Value, json};

use crate::*;

/// Read, and holding nothing unknown to this version (F622).
fn accepts<T: serde::de::DeserializeOwned + serde::Serialize>(value: Value) -> bool {
    serde_json::from_value::<T>(value).is_ok_and(|read| only_known(read).is_ok())
}

fn view(slot: u64) -> VideoView {
    VideoView {
        slot: VideoSlot::new(slot).unwrap(),
        mark: ViewMark(1),
        user_id: UserId::new(4).unwrap(),
        kind: VideoKind::Share,
        version: ViewVersion::Full,
        audio: ViewAudio::On,
    }
}

fn served(slot: u64) -> ServedView {
    ServedView {
        slot: VideoSlot::new(slot).unwrap(),
        mark: ViewMark(1),
        version: ViewVersion::Light,
    }
}

fn track(mid: &str, role: TrackRole) -> OfferedTrack {
    OfferedTrack {
        mid: MediaId::new(mid).unwrap(),
        role,
    }
}

#[test]
fn definitions_have_a_size_and_an_order() {
    let ordered = [
        (VideoDefinition::P480, "p480", (854, 480)),
        (VideoDefinition::P720, "p720", (1280, 720)),
        (VideoDefinition::P1080, "p1080", (1920, 1080)),
        (VideoDefinition::P1440, "p1440", (2560, 1440)),
    ];
    for (definition, word, size) in ordered {
        assert_eq!(definition.size(), size);
        assert_eq!(serde_json::to_value(definition).unwrap(), json!(word));
    }
    assert!(ordered.is_sorted_by_key(|(definition, _, _)| *definition));
    assert!(!accepts::<VideoDefinition>(json!("p2160")));
    assert!(!accepts::<VideoDefinition>(json!(720)));
}

/// F472: a share is never smaller than 720p; F473: a webcam never larger
/// than 1080p.
#[test]
fn a_share_and_a_webcam_have_their_own_definitions() {
    for (word, share, webcam) in [
        ("p480", false, true),
        ("p720", true, true),
        ("p1080", true, true),
        ("p1440", true, false),
    ] {
        assert_eq!(accepts::<ShareDefinition>(json!(word)), share, "{word}");
        assert_eq!(accepts::<WebcamDefinition>(json!(word)), webcam, "{word}");
    }
    let error = ShareDefinition::new(VideoDefinition::P480).unwrap_err();
    assert_eq!(
        error,
        ValidationError::OutOfRange {
            field: "share_definition",
            min: 720,
            max: 1440,
            actual: 480
        }
    );
    let share = ShareDefinition::new(VideoDefinition::P1080).unwrap();
    assert_eq!(share.get(), VideoDefinition::P1080);
    let webcam = WebcamDefinition::new(VideoDefinition::P480).unwrap();
    assert_eq!(webcam.get(), VideoDefinition::P480);
}

#[test]
fn a_frame_rate_is_30_or_60() {
    for (fps, rate) in [(30, FrameRate::Fps30), (60, FrameRate::Fps60)] {
        assert_eq!(FrameRate::from_fps(fps).unwrap(), rate);
        assert_eq!(rate.fps(), fps);
        assert_eq!(serde_json::to_value(rate).unwrap(), json!(fps));
    }
    for refused in [0, 15, 29, 31, 45, 59, 61, 120, u32::MAX] {
        assert!(FrameRate::from_fps(refused).is_err(), "{refused}");
        assert!(!accepts::<FrameRate>(json!(refused)), "{refused}");
    }
    assert!(!accepts::<FrameRate>(json!("30")));
}

#[test]
fn webcam_limits_are_bounded() {
    for (kbps, accepted) in [(499, false), (500, true), (6000, true), (6001, false)] {
        assert_eq!(WebcamBitrate::new(kbps).is_ok(), accepted, "{kbps}");
    }
    for (count, accepted) in [(0, false), (1, true), (16, true), (17, false)] {
        assert_eq!(WebcamsPerChannel::new(count).is_ok(), accepted, "{count}");
    }
}

/// F470, F472, F473: the limits of a server never set.
#[test]
fn default_limits() {
    assert_eq!(
        serde_json::to_value(VideoLimits::default()).unwrap(),
        json!({"share_definition": "p1440", "share_frame_rate": 60, "share_bitrate": 8000,
               "webcam_definition": "p1080", "webcam_bitrate": 3000, "webcams_per_channel": 8})
    );
}

#[test]
fn slots_belong_to_shares_then_to_webcams() {
    for slot in 0..=2 {
        assert_eq!(VideoSlot::new(slot).unwrap().kind(), VideoKind::Share);
    }
    for slot in 3..=18 {
        assert_eq!(VideoSlot::new(slot).unwrap().kind(), VideoKind::Webcam);
    }
    assert!(VideoSlot::new(19).is_err());
    assert_eq!(VideoSlot::FIRST, VideoSlot::new(0).unwrap());
}

#[test]
fn a_mark_is_a_byte_that_wraps() {
    assert_eq!(ViewMark(0).next(), ViewMark(1));
    assert_eq!(ViewMark(255).next(), ViewMark(0));
    assert!(accepts::<ViewMark>(json!(255)));
    assert!(!accepts::<ViewMark>(json!(256)));
    assert!(!accepts::<ViewMark>(json!(-1)));
}

/// F461: 3 shares and 16 webcams, all at once.
#[test]
fn a_viewer_has_at_most_19_views() {
    let all: Vec<_> = (0..19).map(view).collect();
    assert!(VideoViews::new(all.clone()).is_ok());
    assert!(VideoViews::new(Vec::new()).is_ok());
    let mut too_many = all;
    too_many.push(view(0));
    assert!(VideoViews::new(too_many).is_err());
}

#[test]
fn served_views_have_one_state_per_slot() {
    assert!(ServedViews::new((0..19).map(served).collect()).is_ok());
    assert!(ServedViews::new(vec![served(3), served(3)]).is_err());
}

#[test]
fn a_version_is_wanted_once() {
    use VideoVersion::{Full, Light};
    for accepted in [vec![], vec![Light], vec![Full, Light]] {
        assert!(WantedVersions::new(accepted).is_ok());
    }
    assert!(WantedVersions::new(vec![Full, Full]).is_err());
    assert!(WantedVersions::new(vec![Full, Light, Full]).is_err());
}

/// 3 lines for one's share, 2 for one's webcam, and 22 of reception.
#[test]
fn an_offer_has_at_most_27_tracks() {
    let tracks = |count: usize| {
        (0..count)
            .map(|index| track(&index.to_string(), TrackRole::ShareFull))
            .collect::<Vec<_>>()
    };
    assert!(OfferedTracks::new(tracks(27)).is_ok());
    assert!(OfferedTracks::new(tracks(28)).is_err());
}
