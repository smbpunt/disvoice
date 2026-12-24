//! Requests of key frames: when, how often, and because of whom.

use super::*;

const MS: Duration = Duration::from_millis(1);

/// F120: a key frame is requested when the viewer is ready, at
/// most once per 500 ms, and not again once it has arrived.
#[test]
fn keyframes_are_requested_for_ready_spectators() {
    let now = Instant::now();
    let mut fanout = fanout(now);
    fanout.set_views(user(3), &[view(0, 1)]);
    assert!(due(&mut fanout, now).is_empty(), "session not ready");
    connect(&mut fanout, 3);
    assert_eq!(due(&mut fanout, now), [1]);
    // Second viewer already ready: request held for 500 ms.
    watch(&mut fanout, 4, 1);
    assert!(due(&mut fanout, now + 100 * MS).is_empty());
    let end = Some(now + 500 * MS);
    assert_eq!(fanout.next_deadline(now + 100 * MS), end);
    // The key frame of the first request serves both.
    assert_eq!(video(&mut fanout, 1, true), [3, 4]);
    assert!(due(&mut fanout, now + 1_000 * MS).is_empty());
    // A ready viewer who is still waiting (key frame lost): each
    // frame requests again, at the pace of the limiter.
    watch(&mut fanout, 5, 1);
    assert_eq!(due(&mut fanout, now + 1_000 * MS), [1]);
    assert_eq!(video(&mut fanout, 1, false), [3, 4]);
    assert!(due(&mut fanout, now + 1_400 * MS).is_empty());
    assert_eq!(due(&mut fanout, now + 1_500 * MS), [1]);
    assert_eq!(video(&mut fanout, 1, true), [3, 4, 5]);
    assert!(due(&mut fanout, now + 2_000 * MS).is_empty());
    // A PLI asks again.
    fanout.picture_lost(user(4), slot(0));
    assert_eq!(due(&mut fanout, now + 2_000 * MS), [1]);
}

/// A sharer who cannot receive the request (lost session): the
/// request is abandoned, no due request or past deadline remains.
/// Its next non-key frame redoes it.
#[test]
fn an_undeliverable_request_does_not_stay_due() {
    let now = Instant::now();
    let mut fanout = fanout(now);
    fanout.set_tracks(user(1), Vec::new());
    watch(&mut fanout, 3, 1);
    assert!(due(&mut fanout, now).is_empty(), "abandoned");
    assert_eq!(fanout.next_deadline(now), None);
    fanout.picture_lost(user(3), slot(0));
    let late = now + Duration::from_secs(5);
    assert_eq!(fanout.next_deadline(late), None, "no past deadline");
    assert!(due(&mut fanout, late).is_empty());
    assert_eq!(fanout.next_deadline(late), None);
    // The viewer still waits: back, the session is asked at once.
    connect(&mut fanout, 1);
    assert_eq!(due(&mut fanout, late), [1]);
    assert!(video(&mut fanout, 1, false).is_empty());
    assert_eq!(due(&mut fanout, late + 500 * MS), [1]);
}

/// F487, F468: a viewer who keeps losing pictures obtains a key frame at most
/// every 2 seconds; the refused loss is granted at the end, not forgotten.
/// Another viewer keeps their own right.
#[test]
fn the_losses_of_a_viewer_are_limited() {
    let start = Instant::now();
    let mut fanout = fanout(start);
    for viewer in [3, 4] {
        watch(&mut fanout, viewer, 1);
    }
    assert_eq!(due(&mut fanout, start), [1]);
    assert_eq!(video(&mut fanout, 1, true), [3, 4]);
    // A loss every 100 ms for 10 seconds, each request answered.
    let mut requests = 0;
    for step in 10..110 {
        let now = start + step * 100 * MS;
        fanout.picture_lost(user(3), slot(0));
        for _ in due(&mut fanout, now) {
            requests += 1;
            assert_eq!(video(&mut fanout, 1, true), [3, 4]);
        }
    }
    assert!((4..=5).contains(&requests), "{requests} requests in 10 s");
    let now = start + 20_000 * MS;
    fanout.picture_lost(user(3), slot(0));
    assert_eq!(due(&mut fanout, now), [1]);
    video(&mut fanout, 1, true);
    // Refused so soon: the deadline is that of their limit.
    let now = now + 600 * MS;
    fanout.picture_lost(user(3), slot(0));
    assert!(due(&mut fanout, now).is_empty());
    let deadline = fanout.next_deadline(now).unwrap();
    assert!(deadline <= now + 2_000 * MS, "{:?}", deadline - now);
    // The other one obtains theirs at once.
    fanout.picture_lost(user(4), slot(0));
    assert_eq!(due(&mut fanout, now), [1]);
    // That key frame served both: nothing more is asked for.
    assert_eq!(video(&mut fanout, 1, true), [3, 4]);
    assert_eq!(fanout.next_deadline(now), None);
    assert!(due(&mut fanout, deadline).is_empty());
}

/// A burst that hits all the videos of a viewer counts as one loss.
#[test]
fn a_burst_on_several_videos_counts_as_one_loss() {
    let now = Instant::now();
    let mut fanout = fanout(now);
    connect(&mut fanout, 3);
    fanout.set_views(user(3), &[view(0, 1), view(1, 2)]);
    assert_eq!(due(&mut fanout, now).len(), 2);
    video(&mut fanout, 1, true);
    video(&mut fanout, 2, true);
    let hit = now + 1_000 * MS;
    fanout.picture_lost(user(3), slot(0));
    assert_eq!(due(&mut fanout, hit), [1]);
    fanout.picture_lost(user(3), slot(1));
    assert_eq!(due(&mut fanout, hit + 60 * MS), [2]);
    // The key frame is lost too: one per video, the next one waits its turn.
    video(&mut fanout, 1, true);
    fanout.picture_lost(user(3), slot(0));
    assert!(due(&mut fanout, hit + 90 * MS).is_empty());
    assert!(due(&mut fanout, hit + 1_900 * MS).is_empty());
    assert_eq!(due(&mut fanout, hit + 2_000 * MS), [1]);
}

/// A slot that waits for its first key frame did not lose it on its way: its
/// PLI is not counted against its viewer.
#[test]
fn waiting_for_a_first_keyframe_is_not_a_loss() {
    let now = Instant::now();
    let mut fanout = fanout(now);
    watch(&mut fanout, 3, 1);
    assert_eq!(due(&mut fanout, now), [1]);
    for step in 1..=3 {
        fanout.picture_lost(user(3), slot(0));
        assert_eq!(due(&mut fanout, now + step * 500 * MS), [1]);
    }
    video(&mut fanout, 1, true);
    fanout.picture_lost(user(3), slot(0));
    assert_eq!(due(&mut fanout, now + 2_000 * MS), [1], "first real loss");
    // A PLI on a slot that shows nothing asks for nothing.
    fanout.picture_lost(user(3), slot(2));
    fanout.picture_lost(user(9), slot(0));
    assert_eq!(fanout.next_deadline(now + 2_000 * MS), None);
}
