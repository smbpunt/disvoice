//! Tests of the screen relay logic: one view per viewer, as in V1.2. Several
//! views and versions: `tests/views.rs`; requests of key frames:
//! `tests/keyframes.rs`; webcams: `tests/webcams.rs`; slow links:
//! `tests/adapt.rs`.

mod adapt;
mod keyframes;
mod views;
mod webcams;

use std::time::Duration;

use disvoice_protocol::h264::fake_picture_head;
use disvoice_protocol::{VideoBitrate, VideoKind, ViewAudio, ViewMark, ViewVersion};

use super::*;
use crate::voice::screen::inspect::Contents;

fn user(id: u64) -> UserId {
    UserId::new(id).unwrap()
}

fn slot(index: u64) -> VideoSlot {
    VideoSlot::new(index).unwrap()
}

fn stream(sharer: u64, version: VideoVersion) -> Stream {
    let video = VideoId::share(user(sharer));
    Stream { video, version }
}

/// Full view of the share of `sharer` on this slot, with its sound.
fn view(index: u64, sharer: u64) -> VideoView {
    VideoView {
        slot: slot(index),
        mark: ViewMark(sharer as u8),
        user_id: user(sharer),
        kind: VideoKind::Share,
        version: ViewVersion::Full,
        audio: ViewAudio::On,
    }
}

/// Tracks of a viewer, for the first three slots.
fn receiving() -> Vec<TrackRole> {
    (0..3)
        .flat_map(|index| {
            let slot = slot(index);
            [TrackRole::View { slot }, TrackRole::ViewAudio { slot }]
        })
        .collect()
}

/// Tracks of a sharer.
fn sending() -> Vec<TrackRole> {
    vec![
        TrackRole::ShareFull,
        TrackRole::ShareLight,
        TrackRole::ShareAudio,
    ]
}

/// The session of this user is established, sending and receiving.
fn connect(fanout: &mut Fanout, id: u64) {
    fanout.set_tracks(user(id), [sending(), receiving()].concat());
}

/// Users 1 (with sound) and 2 (without) share, and their sessions are
/// established; those of the viewers are not.
fn fanout(now: Instant) -> Fanout {
    let mut fanout = Fanout::new(VideoLimits::default());
    fanout.start_share(user(1), ShareAudio::WithAudio, now);
    fanout.start_share(user(2), ShareAudio::Silent, now);
    connect(&mut fanout, 1);
    connect(&mut fanout, 2);
    fanout
}

/// `viewer` watches the share of `sharer` alone, their session established.
fn watch(fanout: &mut Fanout, viewer: u64, sharer: u64) {
    connect(fanout, viewer);
    fanout.set_views(user(viewer), &[view(0, sharer)]);
}

/// Limits of the shares at `kbps`, otherwise those by default.
fn capped(kbps: u32) -> VideoLimits {
    VideoLimits {
        share_bitrate: VideoBitrate::from_kbps(kbps).unwrap(),
        ..VideoLimits::default()
    }
}

/// Frame of `bytes` bytes, following the previous one, of a picture that
/// fits in every definition.
fn frame(bytes: usize, keyframe: bool) -> FrameInfo {
    FrameInfo {
        bytes,
        contents: Contents::of(&fake_picture_head(keyframe.then_some((640, 360)))),
        contiguous: true,
    }
}

/// The same, of 320 bytes.
fn image(keyframe: bool) -> FrameInfo {
    frame(320, keyframe)
}

/// Viewers who receive this picture.
fn picture_at(fanout: &mut Fanout, stream: Stream, frame: FrameInfo, now: Instant) -> Vec<u64> {
    let mut targets = Vec::new();
    fanout.picture(stream, frame, now, &mut targets);
    targets.iter().map(|target| target.viewer.get()).collect()
}

fn video_at(fanout: &mut Fanout, sharer: u64, frame: FrameInfo, now: Instant) -> Vec<u64> {
    picture_at(fanout, stream(sharer, VideoVersion::Full), frame, now)
}

fn video(fanout: &mut Fanout, sharer: u64, keyframe: bool) -> Vec<u64> {
    video_at(fanout, sharer, image(keyframe), Instant::now())
}

fn light(fanout: &mut Fanout, sharer: u64, keyframe: bool) -> Vec<u64> {
    let stream = stream(sharer, VideoVersion::Light);
    picture_at(fanout, stream, image(keyframe), Instant::now())
}

fn audio(fanout: &mut Fanout, sharer: u64) -> Vec<u64> {
    let mut targets = Vec::new();
    fanout.sound(user(sharer), 320, Instant::now(), &mut targets);
    targets.iter().map(|target| target.viewer.get()).collect()
}

/// Streams whose sender is asked for a key frame at `now`.
fn due_streams(fanout: &mut Fanout, now: Instant) -> Vec<Stream> {
    let mut due = Vec::new();
    fanout.take_keyframe_requests(now, &mut due);
    due
}

/// The same, sharers alone.
fn due(fanout: &mut Fanout, now: Instant) -> Vec<u64> {
    let due = due_streams(fanout, now);
    due.iter().map(|stream| stream.video.user.get()).collect()
}

/// Only the session seated in voice, which shares or watches, opens
/// its `screen` session.
#[test]
fn only_the_seated_session_in_use_may_open() {
    assert_eq!(may_open(Some(4), 4, true), Ok(()));
    let refused = Err(ErrorCode::InvalidState);
    assert_eq!(may_open(Some(4), 4, false), refused);
    assert_eq!(may_open(Some(4), 5, true), refused);
    assert_eq!(may_open(None, 4, true), refused);
}

/// F122: the sound of a share announced without sound is not relayed; F456:
/// it is as soon as the share changes for a source with sound, and the
/// picture goes on.
#[test]
fn a_silent_share_relays_no_sound() {
    let mut fanout = fanout(Instant::now());
    watch(&mut fanout, 3, 1);
    watch(&mut fanout, 4, 2);
    assert_eq!(video(&mut fanout, 1, true), [3]);
    assert_eq!(video(&mut fanout, 2, true), [4]);
    assert_eq!(audio(&mut fanout, 1), [3]);
    assert!(audio(&mut fanout, 2).is_empty());
    fanout.update_share(user(2), ShareAudio::WithAudio);
    assert_eq!(audio(&mut fanout, 2), [4]);
    assert_eq!(video(&mut fanout, 2, false), [4]);
    fanout.update_share(user(1), ShareAudio::Silent);
    assert!(audio(&mut fanout, 1).is_empty());
}

/// F120: nothing is relayed to whoever does not watch, nor before their
/// session is ready; they start with a key frame, the sound follows.
#[test]
fn spectators_start_with_a_keyframe_then_get_the_sound() {
    let mut fanout = fanout(Instant::now());
    connect(&mut fanout, 4);
    assert!(video(&mut fanout, 1, true).is_empty(), "nobody");
    fanout.set_views(user(3), &[view(0, 1)]);
    assert!(video(&mut fanout, 1, true).is_empty(), "not ready");
    connect(&mut fanout, 3);
    assert!(video(&mut fanout, 1, false).is_empty(), "key frame");
    assert!(
        audio(&mut fanout, 1).is_empty(),
        "sound after the key frame"
    );
    assert_eq!(video(&mut fanout, 1, true), [3]);
    assert_eq!(video(&mut fanout, 1, false), [3]);
    assert_eq!(audio(&mut fanout, 1), [3]);
    assert!(video(&mut fanout, 2, true).is_empty(), "other share");
}

/// A session that became ready (renegotiation that adds the track, or
/// session reopened after an ICE loss) restarts from a key frame, even
/// if it had already received one; its sound too.
#[test]
fn a_session_ready_again_restarts_from_a_keyframe() {
    let now = Instant::now();
    let mut fanout = fanout(now);
    watch(&mut fanout, 3, 1);
    assert_eq!(video(&mut fanout, 1, true), [3]);
    assert!(due(&mut fanout, now).is_empty(), "already served");
    fanout.set_tracks(user(3), Vec::new());
    assert!(video(&mut fanout, 1, false).is_empty(), "session closed");
    connect(&mut fanout, 3);
    assert_eq!(due(&mut fanout, now), [1]);
    assert!(video(&mut fanout, 1, false).is_empty());
    assert!(audio(&mut fanout, 1).is_empty());
    assert_eq!(video(&mut fanout, 1, true), [3]);
    // Whoever watches nothing waits for nothing.
    connect(&mut fanout, 9);
    assert!(due(&mut fanout, now + Duration::from_secs(1)).is_empty());
}

/// A gap in what the sharer sends: all its viewers restart
/// from a key frame, requested right away. The sound, which goes with the
/// share, is not cut (F468).
#[test]
fn a_gap_from_the_sharer_waits_for_a_keyframe() {
    let now = Instant::now();
    let mut fanout = fanout(now);
    watch(&mut fanout, 3, 1);
    watch(&mut fanout, 4, 1);
    assert_eq!(due(&mut fanout, now), [1]);
    assert_eq!(video(&mut fanout, 1, true), [3, 4]);
    assert_eq!(video(&mut fanout, 1, false), [3, 4]);
    let gap = FrameInfo {
        contiguous: false,
        ..image(false)
    };
    assert!(video_at(&mut fanout, 1, gap, now).is_empty());
    assert!(video(&mut fanout, 1, false).is_empty());
    assert_eq!(audio(&mut fanout, 1), [3, 4]);
    assert_eq!(due(&mut fanout, now + Duration::from_millis(500)), [1]);
    // A key frame after a gap is decodable: it passes.
    let keyframe_after_gap = FrameInfo {
        contiguous: false,
        ..image(true)
    };
    let back = video_at(&mut fanout, 1, keyframe_after_gap, now);
    assert_eq!(back, [3, 4]);
    assert_eq!(video(&mut fanout, 1, false), [3, 4]);
}

/// F125: a frame refused by the cap is a gap; the viewers
/// restart from the next key frame, which finds room in the cap
/// because the frames that nobody can receive do not wear it down.
#[test]
fn an_image_over_the_cap_waits_for_the_next_keyframe() {
    let now = Instant::now();
    let mut fanout = Fanout::new(capped(1000));
    fanout.start_share(user(1), ShareAudio::Silent, now);
    connect(&mut fanout, 1);
    watch(&mut fanout, 3, 1);
    assert_eq!(due(&mut fanout, now), [1]);
    assert_eq!(video_at(&mut fanout, 1, frame(100_000, true), now), [3]);
    let refused = video_at(&mut fanout, 1, frame(30_000, false), now);
    assert!(refused.is_empty(), "beyond one second of cap");
    // The next one would fit, but the viewer waits for a key frame.
    let after = now + Duration::from_millis(10);
    assert!(video_at(&mut fanout, 1, frame(10_000, false), after).is_empty());
    assert_eq!(due(&mut fanout, now + Duration::from_millis(500)), [1]);
    // The ignored frames cost nothing: the key frame passes as soon as the
    // debt of the first allows it.
    let later = now + Duration::from_millis(650);
    assert_eq!(video_at(&mut fanout, 1, frame(100_000, true), later), [3]);
}

/// Switch from one share to another: restart from a key frame of the
/// new one, without receiving anything from the old one.
#[test]
fn switching_shares_restarts_from_a_keyframe() {
    let now = Instant::now();
    let mut fanout = fanout(now);
    watch(&mut fanout, 3, 1);
    assert_eq!(due(&mut fanout, now), [1]);
    assert_eq!(video(&mut fanout, 1, true), [3]);
    fanout.set_views(user(3), &[view(0, 2)]);
    assert_eq!(due(&mut fanout, now), [2]);
    assert!(video(&mut fanout, 1, false).is_empty());
    assert!(audio(&mut fanout, 1).is_empty());
    assert!(video(&mut fanout, 2, false).is_empty());
    assert_eq!(video(&mut fanout, 2, true), [3]);
    fanout.set_views(user(3), &[]);
    assert!(video(&mut fanout, 2, true).is_empty());
    assert!(!fanout.has_use(user(3)));
}

/// F124: a stopped share has no more viewers; leaving voice
/// stops their share and what they were watching.
#[test]
fn stopped_shares_and_departures_release_everyone() {
    let mut fanout = fanout(Instant::now());
    watch(&mut fanout, 3, 1);
    watch(&mut fanout, 1, 2);
    assert!(fanout.has_use(user(3)));
    fanout.left(user(1));
    assert!(!fanout.has_use(user(3)), "its share stopped");
    assert!(!fanout.has_use(user(1)));
    assert!(video(&mut fanout, 1, true).is_empty(), "no more share");
    assert!(video(&mut fanout, 2, true).is_empty());
    fanout.stop(VideoId::share(user(2)));
    assert!(!fanout.has_use(user(2)));
}

/// F125: the cap applies to each share, and changes live.
#[test]
fn the_cap_holds_each_share_and_changes_live() {
    let now = Instant::now();
    let mut fanout = Fanout::new(capped(1000));
    fanout.start_share(user(1), ShareAudio::Silent, now);
    connect(&mut fanout, 1);
    watch(&mut fanout, 3, 1);
    let keyframe = |bytes| frame(bytes, true);
    // 125,000 bytes per second, one second of burst: a frame that
    // fills it passes, the next one does not.
    assert_eq!(video_at(&mut fanout, 1, keyframe(125_000), now), [3]);
    let soon = now + Duration::from_millis(10);
    assert!(video_at(&mut fanout, 1, keyframe(2_000), soon).is_empty());
    fanout.set_limits(capped(8000), soon);
    assert_eq!(video_at(&mut fanout, 1, keyframe(900_000), soon), [3]);
}

/// Session of the sharer reopened (ICE loss): its flow restarts from zero,
/// its viewers wait for a key frame; a share without viewers
/// requests nothing.
#[test]
fn a_reopened_sharer_session_restarts_its_viewers() {
    let now = Instant::now();
    let mut fanout = fanout(now);
    let reopen = |fanout: &mut Fanout, id| {
        fanout.set_tracks(user(id), Vec::new());
        connect(fanout, id);
    };
    reopen(&mut fanout, 2);
    assert!(due(&mut fanout, now).is_empty(), "nobody watches");
    watch(&mut fanout, 3, 1);
    assert_eq!(video(&mut fanout, 1, true), [3]);
    assert!(due(&mut fanout, now).is_empty(), "served");
    reopen(&mut fanout, 1);
    assert!(video(&mut fanout, 1, false).is_empty());
    assert_eq!(due(&mut fanout, now), [1]);
    assert_eq!(video(&mut fanout, 1, true), [3]);
}
