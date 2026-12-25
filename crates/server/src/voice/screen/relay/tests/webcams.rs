//! Webcams: relayed like the shares, next to them (F457, F470, F474, F476).

use disvoice_protocol::{VideoDefinition, WebcamBitrate, WebcamDefinition};

use super::*;

pub(super) fn webcam(user_id: u64, version: VideoVersion) -> Stream {
    let video = VideoId::webcam(user(user_id));
    Stream { video, version }
}

/// Full view of the webcam of `user_id`, on the first slot of the webcams.
pub(super) fn webcam_view(user_id: u64) -> VideoView {
    VideoView {
        slot: slot(3),
        kind: VideoKind::Webcam,
        audio: ViewAudio::Off,
        ..view(0, user_id)
    }
}

/// User 1 shares and has their webcam on, user 3 watches both.
fn both(now: Instant) -> Fanout {
    let mut fanout = fanout(now);
    fanout.start_webcam(user(1), now);
    let webcams = [TrackRole::WebcamFull, TrackRole::WebcamLight];
    fanout.set_tracks(user(1), [sending(), webcams.to_vec()].concat());
    let webcam = TrackRole::View { slot: slot(3) };
    fanout.set_tracks(user(3), [receiving(), vec![webcam]].concat());
    fanout.set_views(user(3), &[view(0, 1), webcam_view(1)]);
    fanout
}

fn webcam_at(fanout: &mut Fanout, frame: FrameInfo, now: Instant) -> Vec<u64> {
    picture_at(fanout, webcam(1, VideoVersion::Full), frame, now)
}

/// F457: the webcam and the share of a same person are two videos, each with
/// its key frames; stopping one leaves the other.
#[test]
fn a_webcam_and_a_share_are_apart() {
    let now = Instant::now();
    let mut fanout = both(now);
    let due = due_streams(&mut fanout, now);
    assert_eq!(due.len(), 2, "{due:?}");
    assert!(due.contains(&webcam(1, VideoVersion::Full)));
    assert_eq!(webcam_at(&mut fanout, image(true), now), [3]);
    assert!(video(&mut fanout, 1, false).is_empty(), "no key frame yet");
    assert_eq!(video(&mut fanout, 1, true), [3]);
    assert_eq!(audio(&mut fanout, 1), [3]);

    fanout.stop(VideoId::share(user(1)));
    assert!(video(&mut fanout, 1, true).is_empty());
    assert_eq!(webcam_at(&mut fanout, image(false), now), [3]);
    fanout.start_share(user(1), ShareAudio::WithAudio, now);
    fanout.stop(VideoId::webcam(user(1)));
    fanout.set_views(user(3), &[view(0, 1), webcam_view(1)]);
    assert_eq!(video(&mut fanout, 1, true), [3]);
    assert!(webcam_at(&mut fanout, image(true), now).is_empty());
}

/// F476: a webcam alone gives a use to the session, until it stops or its
/// owner leaves, their share as well.
#[test]
fn a_webcam_gives_a_use_to_the_session() {
    let now = Instant::now();
    let mut fanout = fanout(now);
    assert!(!fanout.has_use(user(4)));
    fanout.start_webcam(user(4), now);
    assert!(fanout.has_use(user(4)));
    fanout.stop(VideoId::webcam(user(4)));
    assert!(!fanout.has_use(user(4)));
    fanout.start_webcam(user(1), now);
    fanout.left(user(1));
    assert!(!fanout.has_use(user(1)));
    assert!(fanout.videos.keys().all(|video| video.user == user(2)));
}

/// F474: a webcam is held within the limits of the webcams, live, and those
/// of the shares change nothing to it.
#[test]
fn a_webcam_is_held_within_its_own_limits() {
    let now = Instant::now();
    let mut fanout = both(now);
    // One second of 1,000 kbit/s, below that of the webcams by default.
    fanout.set_limits(capped(1_000), now);
    assert_eq!(webcam_at(&mut fanout, frame(200_000, true), now), [3]);
    let lowered = VideoLimits {
        webcam_definition: WebcamDefinition::new(VideoDefinition::P480).unwrap(),
        webcam_bitrate: WebcamBitrate::new(500).unwrap(),
        ..VideoLimits::default()
    };
    fanout.set_limits(lowered, now);
    assert!(webcam_at(&mut fanout, frame(200_000, true), now).is_empty());
    assert_eq!(video_at(&mut fanout, 1, frame(200_000, true), now), [3]);
    assert_eq!(webcam_at(&mut fanout, image(true), now), [3]);
}

/// F476: the session of the sender opened again, the viewers of the webcam
/// wait for a key frame, which is requested.
#[test]
fn a_reopened_session_restarts_the_viewers_of_the_webcam() {
    let now = Instant::now();
    let mut fanout = both(now);
    assert_eq!(webcam_at(&mut fanout, image(true), now), [3]);
    due_streams(&mut fanout, now);
    fanout.set_tracks(user(1), Vec::new());
    fanout.set_tracks(user(1), vec![TrackRole::WebcamFull]);
    assert!(webcam_at(&mut fanout, image(false), now).is_empty());
    let later = now + Duration::from_secs(1);
    let due = due_streams(&mut fanout, later);
    assert_eq!(due, [webcam(1, VideoVersion::Full)]);
    assert_eq!(webcam_at(&mut fanout, image(true), later), [3]);
}
