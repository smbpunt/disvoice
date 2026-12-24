//! Several views at once, versions, pauses and marks (F456, F461, F465,
//! F466, F468).

use super::*;

const FULL: VideoVersion = VideoVersion::Full;
const LIGHT: VideoVersion = VideoVersion::Light;

fn light_view(index: u64, sharer: u64) -> VideoView {
    VideoView {
        version: ViewVersion::Light,
        ..view(index, sharer)
    }
}

fn paused(index: u64, sharer: u64) -> VideoView {
    VideoView {
        version: ViewVersion::Paused,
        audio: ViewAudio::Off,
        ..view(index, sharer)
    }
}

fn targets(fanout: &mut Fanout, sharer: u64, version: VideoVersion) -> Vec<Target> {
    let mut targets = Vec::new();
    let now = Instant::now();
    fanout.picture(stream(sharer, version), image(true), now, &mut targets);
    targets
}

/// F461: three shares at once, each on its slot and under its mark, each with
/// its own sound; removing one does not touch the others.
#[test]
fn three_shares_are_watched_at_once() {
    let now = Instant::now();
    let mut fanout = fanout(now);
    fanout.start_share(user(5), ShareAudio::WithAudio, now);
    connect(&mut fanout, 5);
    connect(&mut fanout, 3);
    let silenced = VideoView {
        audio: ViewAudio::Off,
        ..view(2, 1)
    };
    fanout.set_views(user(3), &[view(0, 5), view(1, 2), silenced]);
    let mut asked = due(&mut fanout, now);
    asked.sort_unstable();
    assert_eq!(asked, [1, 2, 5]);
    for (sharer, index) in [(5, 0), (2, 1), (1, 2)] {
        let expected = Target {
            viewer: user(3),
            slot: slot(index),
            mark: ViewMark(sharer as u8),
        };
        assert_eq!(targets(&mut fanout, sharer, FULL), [expected]);
    }
    let mut sound = Vec::new();
    fanout.sound(user(5), 320, now, &mut sound);
    assert_eq!(sound.len(), 1);
    assert_eq!((sound[0].slot, sound[0].mark), (slot(0), ViewMark(5)));
    assert!(audio(&mut fanout, 1).is_empty(), "sound off");
    fanout.set_views(user(3), &[view(0, 5), silenced]);
    assert!(video(&mut fanout, 2, true).is_empty());
    assert_eq!(video(&mut fanout, 5, false), [3], "goes on without a gap");
    assert_eq!(video(&mut fanout, 1, false), [3]);
    assert!(due(&mut fanout, now + Duration::from_secs(9)).is_empty());
}

/// F468: a change of version keeps the previous one until the key frame of
/// the new one, and never cuts the sound.
#[test]
fn a_change_of_version_keeps_the_previous_one_until_its_keyframe() {
    let now = Instant::now();
    let mut fanout = fanout(now);
    watch(&mut fanout, 3, 1);
    due(&mut fanout, now);
    assert_eq!(video(&mut fanout, 1, true), [3]);
    fanout.set_views(user(3), &[light_view(0, 1)]);
    assert_eq!(due_streams(&mut fanout, now), [stream(1, LIGHT)]);
    assert!(light(&mut fanout, 1, false).is_empty());
    assert_eq!(video(&mut fanout, 1, false), [3], "still the full one");
    assert_eq!(audio(&mut fanout, 1), [3]);
    assert_eq!(light(&mut fanout, 1, true), [3]);
    assert!(video(&mut fanout, 1, false).is_empty(), "replaced");
    assert!(video(&mut fanout, 1, true).is_empty());
    assert_eq!(light(&mut fanout, 1, false), [3]);
    assert_eq!(audio(&mut fanout, 1), [3]);
    // There and back before the key frame: nothing was interrupted.
    fanout.set_views(user(3), &[view(0, 1)]);
    fanout.set_views(user(3), &[light_view(0, 1)]);
    assert_eq!(light(&mut fanout, 1, false), [3]);
}

/// A gap in the previous version during the change: the picture waits for the
/// new one, whose key frame alone is requested; the sound goes on.
#[test]
fn a_gap_during_a_change_of_version_asks_for_the_new_one_only() {
    let now = Instant::now();
    let mut fanout = fanout(now);
    watch(&mut fanout, 3, 1);
    due(&mut fanout, now);
    video(&mut fanout, 1, true);
    fanout.set_views(user(3), &[light_view(0, 1)]);
    let gap = FrameInfo {
        contiguous: false,
        ..image(false)
    };
    assert!(video_at(&mut fanout, 1, gap, now).is_empty());
    assert!(video(&mut fanout, 1, true).is_empty(), "no longer wanted");
    let later = now + Duration::from_secs(1);
    assert_eq!(due_streams(&mut fanout, later), [stream(1, LIGHT)]);
    assert_eq!(audio(&mut fanout, 1), [3]);
    assert_eq!(light(&mut fanout, 1, true), [3]);
}

/// F465, F466: paused, a view receives neither picture nor sound, but still
/// counts; resumed, it starts from a key frame, the sound after it.
#[test]
fn a_paused_view_receives_nothing_then_restarts_from_a_keyframe() {
    let now = Instant::now();
    let mut fanout = fanout(now);
    connect(&mut fanout, 3);
    fanout.set_views(user(3), &[view(0, 1), view(1, 2)]);
    due(&mut fanout, now);
    video(&mut fanout, 1, true);
    video(&mut fanout, 2, true);
    fanout.set_views(user(3), &[paused(0, 1), view(1, 2)]);
    for keyframe in [false, true] {
        assert!(video(&mut fanout, 1, keyframe).is_empty());
        assert!(light(&mut fanout, 1, keyframe).is_empty());
        assert_eq!(video(&mut fanout, 2, keyframe), [3], "the other goes on");
    }
    assert!(audio(&mut fanout, 1).is_empty());
    let later = now + Duration::from_secs(1);
    assert!(due(&mut fanout, later).is_empty());
    fanout.set_views(user(3), &[paused(0, 1)]);
    assert!(fanout.has_use(user(3)), "a paused view is still watched");
    fanout.set_views(user(3), &[view(0, 1)]);
    assert_eq!(due(&mut fanout, later), [1]);
    assert!(video(&mut fanout, 1, false).is_empty());
    assert!(audio(&mut fanout, 1).is_empty(), "sound after the picture");
    assert_eq!(video(&mut fanout, 1, true), [3]);
    assert_eq!(audio(&mut fanout, 1), [3]);
}

/// A new mark is a new view, even of the same video: the viewer drops what
/// carries the previous one, so it starts from a key frame.
#[test]
fn a_new_mark_restarts_from_a_keyframe() {
    let mut fanout = fanout(Instant::now());
    watch(&mut fanout, 3, 1);
    video(&mut fanout, 1, true);
    let renewed = VideoView {
        mark: ViewMark(77),
        ..view(0, 1)
    };
    fanout.set_views(user(3), &[renewed]);
    assert!(video(&mut fanout, 1, false).is_empty());
    assert!(audio(&mut fanout, 1).is_empty());
    assert_eq!(targets(&mut fanout, 1, FULL)[0].mark, ViewMark(77));
    // Another video under the same mark: neither is the old one relayed.
    let other = VideoView {
        user_id: user(2),
        ..renewed
    };
    fanout.set_views(user(3), &[other]);
    assert!(video(&mut fanout, 1, true).is_empty());
    assert!(video(&mut fanout, 2, false).is_empty());
}

/// A view asked for before its track is open is served as soon as it opens.
#[test]
fn a_view_waits_for_its_track() {
    let now = Instant::now();
    let mut fanout = fanout(now);
    let first = TrackRole::View { slot: slot(0) };
    fanout.set_tracks(user(3), vec![first]);
    fanout.set_views(user(3), &[view(0, 1), view(1, 2)]);
    assert_eq!(due(&mut fanout, now), [1]);
    assert_eq!(video(&mut fanout, 1, true), [3]);
    assert!(video(&mut fanout, 2, true).is_empty());
    assert!(audio(&mut fanout, 1).is_empty(), "no track for the sound");
    connect(&mut fanout, 3);
    assert_eq!(due(&mut fanout, now), [2]);
    assert_eq!(video(&mut fanout, 1, false), [3], "goes on");
    assert_eq!(audio(&mut fanout, 1), [3]);
    assert_eq!(video(&mut fanout, 2, true), [3]);
}

/// A view on a video that is not there is ignored.
#[test]
fn a_view_on_an_absent_video_is_ignored() {
    let now = Instant::now();
    let mut fanout = fanout(now);
    connect(&mut fanout, 3);
    fanout.set_views(user(3), &[view(0, 8), view(1, 2)]);
    assert_eq!(due(&mut fanout, now), [2]);
    assert_eq!(video(&mut fanout, 2, true), [3]);
    assert!(video(&mut fanout, 8, true).is_empty());
    fanout.set_views(user(3), &[view(0, 8)]);
    assert!(!fanout.has_use(user(3)));
}

/// Each version has its gaps and its cap: what happens to one leaves the
/// other alone. The sound counts once, with the full version if someone
/// receives it.
#[test]
fn each_version_has_its_own_gaps_and_cap() {
    let now = Instant::now();
    let mut fanout = fanout(now);
    for viewer in [3, 4] {
        connect(&mut fanout, viewer);
    }
    fanout.set_views(user(3), &[view(0, 1)]);
    fanout.set_views(user(4), &[light_view(0, 1)]);
    let keyframe = |bytes| FrameInfo {
        bytes,
        ..image(true)
    };
    // 2,000 kbit/s for the light one: 250,000 bytes, not one more.
    let small = stream(1, LIGHT);
    assert!(picture_at(&mut fanout, small, keyframe(250_001), now).is_empty());
    assert_eq!(picture_at(&mut fanout, small, keyframe(249_000), now), [4]);
    assert_eq!(video_at(&mut fanout, 1, keyframe(900_000), now), [3]);
    let mut sound = Vec::new();
    fanout.sound(user(1), 1_275, now, &mut sound);
    assert_eq!(sound.len(), 2);
    let last = FrameInfo {
        bytes: 1_000,
        ..image(false)
    };
    assert_eq!(
        picture_at(&mut fanout, small, last, now),
        [4],
        "not charged"
    );
    // The full viewer pauses: the sound now weighs on the light version.
    fanout.set_views(user(3), &[paused(0, 1)]);
    fanout.sound(user(1), 1_275, now, &mut sound);
    let tiny = FrameInfo {
        bytes: 1,
        ..image(false)
    };
    let soon = now + Duration::from_millis(5);
    assert!(picture_at(&mut fanout, small, tiny, soon).is_empty());
    let paid_back = now + Duration::from_millis(6);
    let resumed = keyframe(1);
    assert_eq!(picture_at(&mut fanout, small, resumed, paid_back), [4]);
}

/// A picture that a lagging shard did not relay is a gap for its viewers
/// alone.
#[test]
fn an_undelivered_picture_is_a_gap_for_its_viewers_only() {
    let now = Instant::now();
    let mut fanout = fanout(now);
    for viewer in [3, 4] {
        watch(&mut fanout, viewer, 1);
    }
    due(&mut fanout, now);
    let relayed = targets(&mut fanout, 1, FULL);
    fanout.undelivered(stream(1, FULL), true, &relayed[..1]);
    assert_eq!(video(&mut fanout, 1, false), [4]);
    assert_eq!(due(&mut fanout, now + Duration::from_secs(1)), [1]);
    assert_eq!(video(&mut fanout, 1, true), [3, 4]);
}

/// F468: the key frame of the new version does not reach a viewer whose shard
/// lags: the previous version goes on, and the key frame is asked for again.
#[test]
fn an_undelivered_change_of_version_keeps_the_previous_one() {
    let now = Instant::now();
    let mut fanout = fanout(now);
    watch(&mut fanout, 3, 1);
    // The very first key frame lost this way starts nothing, sound included.
    due(&mut fanout, now);
    let relayed = targets(&mut fanout, 1, FULL);
    fanout.undelivered(stream(1, FULL), true, &relayed);
    assert!(video(&mut fanout, 1, false).is_empty());
    assert!(audio(&mut fanout, 1).is_empty());
    assert_eq!(video(&mut fanout, 1, true), [3]);

    fanout.set_views(user(3), &[light_view(0, 1)]);
    due(&mut fanout, now);
    let relayed = targets(&mut fanout, 1, LIGHT);
    fanout.undelivered(stream(1, LIGHT), true, &relayed);
    assert_eq!(video(&mut fanout, 1, false), [3], "still the full one");
    assert!(light(&mut fanout, 1, false).is_empty());
    let later = now + Duration::from_secs(1);
    assert_eq!(due_streams(&mut fanout, later), [stream(1, LIGHT)]);
    assert_eq!(light(&mut fanout, 1, true), [3]);
    // A key frame of the version already served is a gap like any other.
    let relayed = targets(&mut fanout, 1, LIGHT);
    fanout.undelivered(stream(1, LIGHT), true, &relayed);
    assert!(light(&mut fanout, 1, false).is_empty());
}

/// A picture dropped before the router saw it is a gap for the version it
/// belongs to.
#[test]
fn a_missed_picture_is_a_gap_in_its_stream() {
    let now = Instant::now();
    let mut fanout = fanout(now);
    watch(&mut fanout, 3, 1);
    due(&mut fanout, now);
    video(&mut fanout, 1, true);
    fanout.picture_missed(stream(1, LIGHT));
    assert_eq!(video(&mut fanout, 1, false), [3]);
    fanout.picture_missed(stream(1, FULL));
    assert!(video(&mut fanout, 1, false).is_empty());
    let later = now + Duration::from_secs(1);
    assert_eq!(due(&mut fanout, later), [1]);
}
