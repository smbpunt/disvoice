use disvoice_protocol::UserId;

use super::*;

/// Fake offer: numbers the `mid`s and notes what became of the lines.
#[derive(Default)]
struct FakeOffer {
    next: u32,
    reopened: Vec<Mid>,
    rested: Vec<Mid>,
}

impl OfferBuilder for FakeOffer {
    fn add_line(&mut self) -> Mid {
        self.next += 1;
        mid(self.next)
    }
    fn reopen_line(&mut self, mid: Mid) {
        self.reopened.push(mid);
    }
    fn rest_line(&mut self, mid: Mid) {
        self.rested.push(mid);
    }
}

fn mid(number: u32) -> Mid {
    Mid::from(number.to_string().as_str())
}

fn user(id: u64) -> TrackSource {
    let user_id = UserId::new(id).unwrap();
    TrackSource::Member { user_id }
}

/// Negotiates what is pending, at `now`; the lines opened.
fn negotiate(
    tracks: &mut OutgoingTracks,
    offer: &mut FakeOffer,
    now: Instant,
) -> Vec<(TrackSource, Mid)> {
    let planned = tracks.plan(offer, now);
    tracks.confirm();
    planned.opened
}

/// Users 1 to `MAX_LINES`, each on the line of their number.
fn full(offer: &mut FakeOffer, now: Instant) -> OutgoingTracks {
    let mut tracks = OutgoingTracks::default();
    for id in 1..=MAX_LINES as u64 {
        tracks.open(user(id));
    }
    assert_eq!(negotiate(&mut tracks, offer, now).len(), MAX_LINES);
    tracks
}

#[test]
fn track_is_routed_only_once_negotiated() {
    let now = Instant::now();
    let mut tracks = OutgoingTracks::default();
    tracks.open(user(2));
    tracks.open(user(2));
    assert!(tracks.has_changes());
    let mut offer = FakeOffer::default();
    let planned = tracks.plan(&mut offer, now);
    assert_eq!(planned.opened, vec![(user(2), mid(1))]);
    assert!(!tracks.has_changes());
    assert_eq!(tracks.route(user(2)), None);
    tracks.confirm();
    assert_eq!(tracks.route(user(2)), Some(mid(1)));
    assert_eq!(tracks.route(user(3)), None);
}

/// F591: the line of who left carries the next to come.
#[test]
fn departure_frees_the_line_for_the_next_arrival() {
    let now = Instant::now();
    let mut tracks = OutgoingTracks::default();
    tracks.open(user(2));
    let mut offer = FakeOffer::default();
    negotiate(&mut tracks, &mut offer, now);
    tracks.stop(user(2), now);
    assert_eq!(tracks.route(user(2)), None);
    negotiate(&mut tracks, &mut offer, now);
    assert_eq!(offer.rested, vec![mid(1)]);
    assert!(!tracks.has_changes());
    tracks.open(user(3));
    let opened = negotiate(&mut tracks, &mut offer, now + LINE_REST);
    assert_eq!(opened, vec![(user(3), mid(1))]);
    assert_eq!(offer.reopened, vec![mid(1)]);
    assert_eq!(tracks.route(user(3)), Some(mid(1)));
    assert_eq!(tracks.route(user(2)), None);
}

/// F591: a packet of who left, late by less than the rest of a line, never
/// comes out under another name. The rest runs from the last packet, not from
/// the answer of the client.
#[test]
fn a_line_rests_before_it_carries_another_voice() {
    let now = Instant::now();
    let mut tracks = OutgoingTracks::default();
    tracks.open(user(2));
    let mut offer = FakeOffer::default();
    negotiate(&mut tracks, &mut offer, now);
    let left = now + Duration::from_secs(60);
    tracks.stop(user(2), left);
    let almost = left + LINE_REST - Duration::from_millis(1);
    negotiate(&mut tracks, &mut offer, almost);
    tracks.open(user(3));
    let opened = negotiate(&mut tracks, &mut offer, almost);
    assert_eq!(opened, vec![(user(3), mid(2))]);
    tracks.open(user(4));
    let opened = negotiate(&mut tracks, &mut offer, left + LINE_REST);
    assert_eq!(opened, vec![(user(4), mid(1))]);
}

#[test]
fn departure_before_negotiation_needs_no_offer() {
    let mut tracks = OutgoingTracks::default();
    tracks.open(user(2));
    tracks.stop(user(2), Instant::now());
    assert!(!tracks.has_changes());
}

/// Gone before the client answered: the line is freed, and nothing was sent.
#[test]
fn departure_during_the_negotiation_frees_the_line() {
    let now = Instant::now();
    let mut tracks = OutgoingTracks::default();
    tracks.open(user(2));
    let mut offer = FakeOffer::default();
    let _ = tracks.plan(&mut offer, now);
    tracks.stop(user(2), now);
    tracks.confirm();
    assert_eq!(tracks.route(user(2)), None);
    assert!(tracks.has_changes());
    negotiate(&mut tracks, &mut offer, now);
    assert_eq!(offer.rested, vec![mid(1)]);
    tracks.open(user(2));
    let opened = negotiate(&mut tracks, &mut offer, now + LINE_REST);
    assert_eq!(opened, vec![(user(2), mid(1))]);
}

#[test]
fn rollback_renegotiates_pending_changes() {
    let now = Instant::now();
    let mut tracks = OutgoingTracks::default();
    tracks.open(user(2));
    let mut offer = FakeOffer::default();
    let _ = tracks.plan(&mut offer, now);
    tracks.open(user(3));
    tracks.rollback(&mut offer);
    assert!(tracks.has_changes());
    // The line of the abandoned offer never existed for the session.
    assert_eq!((offer.reopened.len(), offer.rested.len()), (0, 0));
    let planned = tracks.plan(&mut offer, now);
    assert_eq!(planned.opened, vec![(user(2), mid(2)), (user(3), mid(3))]);
}

/// F591: the session changes a line before the answer; the rollback undoes it,
/// both ways.
#[test]
fn rollback_puts_the_lines_back_in_the_session() {
    let now = Instant::now();
    let mut tracks = OutgoingTracks::default();
    tracks.open(user(2));
    tracks.open(user(3));
    let mut offer = FakeOffer::default();
    negotiate(&mut tracks, &mut offer, now);
    tracks.stop(user(2), now);
    negotiate(&mut tracks, &mut offer, now);
    let later = now + LINE_REST;
    tracks.stop(user(3), later);
    tracks.open(user(4));
    let mut abandoned = FakeOffer::default();
    let _ = tracks.plan(&mut abandoned, later);
    assert_eq!(abandoned.reopened, vec![mid(1)]);
    assert_eq!(abandoned.rested, vec![mid(2)]);
    let mut undone = FakeOffer::default();
    tracks.rollback(&mut undone);
    assert_eq!(undone.rested, vec![mid(1)]);
    assert_eq!(undone.reopened, vec![mid(2)]);
    let mut again = FakeOffer::default();
    let opened = negotiate(&mut tracks, &mut again, later);
    assert_eq!(opened, vec![(user(4), mid(1))]);
    assert_eq!(again.reopened, vec![mid(1)]);
    assert_eq!(again.rested, vec![mid(2)]);
}

/// F544: the music has its own track, that nobody's departure touches.
#[test]
fn the_music_has_a_track_of_its_own() {
    let now = Instant::now();
    let mut tracks = OutgoingTracks::default();
    tracks.open(user(2));
    tracks.open(TrackSource::Music);
    let mut offer = FakeOffer::default();
    assert_eq!(negotiate(&mut tracks, &mut offer, now).len(), 2);
    tracks.stop(user(2), now);
    assert_eq!(tracks.route(user(2)), None);
    assert_eq!(tracks.route(TrackSource::Music), Some(mid(2)));
    // Other music: the same track.
    negotiate(&mut tracks, &mut offer, now);
    tracks.open(TrackSource::Music);
    assert!(!tracks.has_changes());
}

/// F591: with all the lines, the one at rest for the longest time serves at
/// once.
#[test]
fn at_the_limit_the_oldest_free_line_serves_without_rest() {
    let now = Instant::now();
    let mut offer = FakeOffer::default();
    let mut tracks = full(&mut offer, now);
    tracks.stop(user(7), now + Duration::from_millis(2));
    tracks.stop(user(9), now + Duration::from_millis(1));
    let soon = now + Duration::from_millis(3);
    negotiate(&mut tracks, &mut offer, soon);
    tracks.open(user(100));
    let opened = negotiate(&mut tracks, &mut offer, soon);
    assert_eq!(opened, vec![(user(100), mid(9))]);
}

/// F591, X172: beyond the limit, a source waits for the next free line, and is
/// told once.
#[test]
fn beyond_the_limit_an_arrival_waits_for_a_free_line() {
    let now = Instant::now();
    let mut offer = FakeOffer::default();
    let mut tracks = full(&mut offer, now);
    tracks.open(user(100));
    let planned = tracks.plan(&mut offer, now);
    assert_eq!(planned.opened, vec![]);
    assert_eq!(planned.without_line, vec![user(100)]);
    tracks.confirm();
    assert_eq!(tracks.plan(&mut offer, now), Planned::default());
    tracks.confirm();
    assert_eq!(tracks.route(user(100)), None);
    tracks.stop(user(1), now);
    // Its line is freed by this offer, and serves in the next.
    assert_eq!(negotiate(&mut tracks, &mut offer, now), vec![]);
    let opened = negotiate(&mut tracks, &mut offer, now);
    assert_eq!(opened, vec![(user(100), mid(1))]);
    assert_eq!(offer.next as usize, MAX_LINES);
}
