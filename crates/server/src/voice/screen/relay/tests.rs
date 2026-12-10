//! Tests of the screen relay logic.

use std::time::Duration;

use super::*;

fn user(id: u64) -> UserId {
    UserId::new(id).unwrap()
}

fn fanout(now: Instant) -> Fanout {
    let mut fanout = Fanout::new(VideoBitrate::DEFAULT);
    fanout.start(user(1), ShareAudio::WithAudio, now);
    fanout.start(user(2), ShareAudio::Silent, now);
    fanout
}

/// Frame of 320 bytes, following the previous one.
fn image(keyframe: bool) -> FrameInfo {
    FrameInfo {
        bytes: 320,
        keyframe,
        contiguous: true,
    }
}

fn video_at(
    fanout: &mut Fanout,
    sharer: u64,
    frame: FrameInfo,
    now: Instant,
    ready: &[u64],
) -> Vec<u64> {
    let mut targets = Vec::new();
    let ready = |viewer: UserId| ready.contains(&viewer.get());
    fanout.video_targets(user(sharer), frame, now, ready, &mut targets);
    targets.into_iter().map(UserId::get).collect()
}

fn video(fanout: &mut Fanout, sharer: u64, keyframe: bool, ready: &[u64]) -> Vec<u64> {
    video_at(fanout, sharer, image(keyframe), Instant::now(), ready)
}

fn audio(fanout: &mut Fanout, sharer: u64, ready: &[u64]) -> Vec<u64> {
    let mut targets = Vec::new();
    let ready = |viewer: UserId| ready.contains(&viewer.get());
    fanout.audio_targets(user(sharer), 320, Instant::now(), ready, &mut targets);
    targets.into_iter().map(UserId::get).collect()
}

fn due(fanout: &Fanout, now: Instant) -> Vec<u64> {
    let mut due = Vec::new();
    fanout.due_keyframe_requests(now, &mut due);
    due.into_iter().map(UserId::get).collect()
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

/// F122: the sound of a share announced without sound is not relayed.
#[test]
fn a_silent_share_relays_no_sound() {
    let now = Instant::now();
    let mut fanout = fanout(now);
    fanout.watch(user(3), user(1), true);
    fanout.watch(user(4), user(2), true);
    assert_eq!(video(&mut fanout, 1, true, &[3]), [3]);
    assert_eq!(video(&mut fanout, 2, true, &[4]), [4]);
    assert_eq!(audio(&mut fanout, 1, &[3]), [3]);
    assert!(audio(&mut fanout, 2, &[4]).is_empty());
}

/// F120: nothing is relayed to whoever does not watch, nor before their
/// session is ready; they start with a key frame, the sound follows.
#[test]
fn spectators_start_with_a_keyframe_then_get_the_sound() {
    let now = Instant::now();
    let mut fanout = fanout(now);
    assert!(video(&mut fanout, 1, true, &[3, 4]).is_empty(), "nobody");
    fanout.watch(user(3), user(1), false);
    assert!(video(&mut fanout, 1, true, &[]).is_empty(), "not ready");
    assert!(video(&mut fanout, 1, false, &[3]).is_empty(), "key frame");
    assert!(
        audio(&mut fanout, 1, &[3]).is_empty(),
        "sound after the key frame"
    );
    assert_eq!(video(&mut fanout, 1, true, &[3]), [3]);
    assert_eq!(video(&mut fanout, 1, false, &[3]), [3]);
    assert_eq!(audio(&mut fanout, 1, &[3]), [3]);
    assert!(
        video(&mut fanout, 2, true, &[3]).is_empty(),
        "autre partage"
    );
}

/// F120: a key frame is requested when the viewer is ready, at
/// most once per 500 ms, and not again once it has arrived.
#[test]
fn keyframes_are_requested_for_ready_spectators() {
    let now = Instant::now();
    let mut fanout = fanout(now);
    fanout.watch(user(3), user(1), false);
    assert!(due(&fanout, now).is_empty(), "session not ready");
    fanout.viewer_ready(user(3));
    assert_eq!(due(&fanout, now), [1]);
    fanout.keyframe_requested(user(1), now);
    // Second viewer already ready: request held for 500 ms.
    fanout.watch(user(4), user(1), true);
    assert!(due(&fanout, now + Duration::from_millis(100)).is_empty());
    assert_eq!(
        fanout.next_deadline(now + Duration::from_millis(100)),
        Some(now + Duration::from_millis(500))
    );
    // The key frame of the first request serves both.
    assert_eq!(video(&mut fanout, 1, true, &[3, 4]), [3, 4]);
    assert!(due(&fanout, now + Duration::from_secs(1)).is_empty());
    // A ready viewer who is still waiting (key frame lost): each
    // frame requests again, at the pace of the limiter.
    fanout.watch(user(5), user(1), false);
    assert_eq!(video(&mut fanout, 1, false, &[3, 4]), [3, 4]);
    assert!(due(&fanout, now + Duration::from_secs(1)).is_empty());
    assert_eq!(video(&mut fanout, 1, false, &[3, 4, 5]), [3, 4]);
    assert_eq!(due(&fanout, now + Duration::from_secs(1)), [1]);
    fanout.keyframe_requested(user(1), now + Duration::from_secs(1));
    assert_eq!(video(&mut fanout, 1, true, &[3, 4, 5]), [3, 4, 5]);
    assert!(due(&fanout, now + Duration::from_secs(2)).is_empty());
    // A PLI asks again.
    fanout.viewer_wants_keyframe(user(4));
    assert_eq!(due(&fanout, now + Duration::from_secs(2)), [1]);
}

/// A sharer who cannot receive the request (lost session): the
/// request is abandoned, no due request or past deadline remains.
/// Its next non-key frame redoes it.
#[test]
fn an_undeliverable_request_does_not_stay_due() {
    let now = Instant::now();
    let mut fanout = fanout(now);
    fanout.watch(user(3), user(1), true);
    fanout.keyframe_requested(user(1), now);
    fanout.viewer_wants_keyframe(user(3));
    let late = now + Duration::from_secs(5);
    assert_eq!(due(&fanout, late), [1]);
    assert_eq!(fanout.next_deadline(late), None, "no past deadline");
    fanout.keyframe_undeliverable(user(1));
    assert!(due(&fanout, late).is_empty());
    assert_eq!(fanout.next_deadline(late), None);
    // The viewer still waits: the next frame requests it again.
    assert!(video(&mut fanout, 1, false, &[3]).is_empty());
    assert_eq!(due(&fanout, late), [1]);
}

/// A session that became ready (renegotiation that adds the track, or
/// session reopened after an ICE loss) restarts from a key frame, even
/// if it had already received one.
#[test]
fn a_session_ready_again_restarts_from_a_keyframe() {
    let now = Instant::now();
    let mut fanout = fanout(now);
    fanout.watch(user(3), user(1), true);
    assert_eq!(video(&mut fanout, 1, true, &[3]), [3]);
    fanout.keyframe_requested(user(1), now);
    fanout.viewer_ready(user(3));
    assert!(video(&mut fanout, 1, false, &[3]).is_empty());
    assert!(audio(&mut fanout, 1, &[3]).is_empty());
    assert_eq!(due(&fanout, now + Duration::from_millis(500)), [1]);
    assert_eq!(video(&mut fanout, 1, true, &[3]), [3]);
    // Whoever watches nothing waits for nothing.
    fanout.viewer_ready(user(9));
    assert!(due(&fanout, now + Duration::from_secs(1)).is_empty());
}

/// A gap in what the sharer sends: all its viewers restart
/// from a key frame, requested right away.
#[test]
fn a_gap_from_the_sharer_waits_for_a_keyframe() {
    let now = Instant::now();
    let mut fanout = fanout(now);
    fanout.watch(user(3), user(1), true);
    fanout.watch(user(4), user(1), true);
    assert_eq!(video(&mut fanout, 1, true, &[3, 4]), [3, 4]);
    fanout.keyframe_requested(user(1), now);
    assert_eq!(video(&mut fanout, 1, false, &[3, 4]), [3, 4]);
    let gap = FrameInfo {
        contiguous: false,
        ..image(false)
    };
    assert!(video_at(&mut fanout, 1, gap, now, &[3, 4]).is_empty());
    assert!(video(&mut fanout, 1, false, &[3, 4]).is_empty());
    assert!(audio(&mut fanout, 1, &[3, 4]).is_empty());
    assert_eq!(due(&fanout, now + Duration::from_millis(500)), [1]);
    // A key frame after a gap is decodable: it passes.
    let keyframe_after_gap = FrameInfo {
        contiguous: false,
        ..image(true)
    };
    let back = video_at(&mut fanout, 1, keyframe_after_gap, now, &[3, 4]);
    assert_eq!(back, [3, 4]);
    assert_eq!(video(&mut fanout, 1, false, &[3, 4]), [3, 4]);
}

/// F125: a frame refused by the cap is a gap; the viewers
/// restart from the next key frame, which finds room in the cap
/// because the frames that nobody can receive do not wear it down.
#[test]
fn an_image_over_the_cap_waits_for_the_next_keyframe() {
    let now = Instant::now();
    let mut fanout = Fanout::new(VideoBitrate::from_kbps(1000).unwrap());
    fanout.start(user(1), ShareAudio::Silent, now);
    fanout.watch(user(3), user(1), true);
    let frame = |bytes, keyframe| FrameInfo {
        bytes,
        keyframe,
        contiguous: true,
    };
    assert_eq!(
        video_at(&mut fanout, 1, frame(100_000, true), now, &[3]),
        [3]
    );
    fanout.keyframe_requested(user(1), now);
    let refused = video_at(&mut fanout, 1, frame(30_000, false), now, &[3]);
    assert!(refused.is_empty(), "beyond one second of cap");
    // The next one would fit, but the viewer waits for a key frame.
    let after = now + Duration::from_millis(10);
    assert!(video_at(&mut fanout, 1, frame(10_000, false), after, &[3]).is_empty());
    assert_eq!(due(&fanout, now + Duration::from_millis(500)), [1]);
    // The ignored frames cost nothing: the key frame passes as soon as the
    // debt of the first allows it.
    let later = now + Duration::from_millis(650);
    let keyframe = video_at(&mut fanout, 1, frame(100_000, true), later, &[3]);
    assert_eq!(keyframe, [3]);
}

/// Switch from one share to another: restart from a key frame of the
/// new one, without receiving anything from the old one.
#[test]
fn switching_shares_restarts_from_a_keyframe() {
    let now = Instant::now();
    let mut fanout = fanout(now);
    fanout.watch(user(3), user(1), true);
    assert_eq!(video(&mut fanout, 1, true, &[3]), [3]);
    fanout.watch(user(3), user(2), true);
    assert_eq!(due(&fanout, now), [2]);
    assert!(video(&mut fanout, 1, false, &[3]).is_empty());
    assert!(video(&mut fanout, 2, false, &[3]).is_empty());
    assert_eq!(video(&mut fanout, 2, true, &[3]), [3]);
    fanout.unwatch(user(3));
    assert!(video(&mut fanout, 2, true, &[3]).is_empty());
    assert!(!fanout.has_use(user(3)));
}

/// F124: a stopped share has no more viewers; leaving voice
/// stops their share and what they were watching.
#[test]
fn stopped_shares_and_departures_release_everyone() {
    let now = Instant::now();
    let mut fanout = fanout(now);
    fanout.watch(user(3), user(1), true);
    fanout.watch(user(1), user(2), true);
    assert!(fanout.has_use(user(3)));
    fanout.left(user(1));
    assert!(!fanout.has_use(user(3)), "its share stopped");
    assert!(!fanout.has_use(user(1)));
    assert!(
        video(&mut fanout, 1, true, &[3]).is_empty(),
        "no more share"
    );
    assert!(video(&mut fanout, 2, true, &[1]).is_empty());
    fanout.stop(user(2));
    assert!(!fanout.has_use(user(2)));
}

/// F125: the cap applies to each share, and changes live.
#[test]
fn the_cap_holds_each_share_and_changes_live() {
    let now = Instant::now();
    let mut fanout = Fanout::new(VideoBitrate::from_kbps(1000).unwrap());
    fanout.start(user(1), ShareAudio::Silent, now);
    fanout.watch(user(3), user(1), true);
    let keyframe = |bytes| FrameInfo {
        bytes,
        keyframe: true,
        contiguous: true,
    };
    // 125,000 bytes per second, one second of burst: a frame that
    // fills it passes, the next one does not.
    assert_eq!(video_at(&mut fanout, 1, keyframe(125_000), now, &[3]), [3]);
    let soon = now + Duration::from_millis(10);
    assert!(video_at(&mut fanout, 1, keyframe(2_000), soon, &[3]).is_empty());
    fanout.set_cap(VideoBitrate::from_kbps(8000).unwrap(), soon);
    assert_eq!(video_at(&mut fanout, 1, keyframe(900_000), soon, &[3]), [3]);
}

/// Session of the sharer reopened (ICE loss): its flow restarts from zero,
/// its viewers wait for a key frame; a share without viewers
/// requests nothing.
#[test]
fn a_reopened_sharer_session_restarts_its_viewers() {
    let now = Instant::now();
    let mut fanout = fanout(now);
    fanout.sharer_ready(user(2));
    assert!(due(&fanout, now).is_empty(), "nobody watches");
    fanout.watch(user(3), user(1), true);
    assert_eq!(video(&mut fanout, 1, true, &[3]), [3]);
    fanout.sharer_ready(user(1));
    assert!(video(&mut fanout, 1, false, &[3]).is_empty());
    assert_eq!(due(&fanout, now), [1]);
    assert_eq!(video(&mut fanout, 1, true, &[3]), [3]);
}
