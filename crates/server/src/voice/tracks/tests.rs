use super::*;

/// Fake offer: numbers the `mid`s.
#[derive(Default)]
struct FakeOffer {
    added: usize,
}

impl OfferBuilder for FakeOffer {
    fn add_track(&mut self) -> Mid {
        self.added += 1;
        mid(self.added)
    }
}

fn mid(number: usize) -> Mid {
    Mid::from(number.to_string().as_str())
}

fn user(id: u64) -> UserId {
    UserId::new(id).unwrap()
}

/// Track on which the voice of `source` goes out.
fn carrier(tracks: &mut OutgoingTracks, source: UserId) -> Option<Mid> {
    tracks.route(source).map(|(mid, _)| mid)
}

/// Tracks negotiated and read for the users 1 to `count`.
fn serving(count: u64) -> (OutgoingTracks, FakeOffer) {
    let mut tracks = OutgoingTracks::default();
    let mut offer = FakeOffer::default();
    (1..=count).for_each(|id| tracks.open(user(id)));
    for (_, mid) in tracks.plan(&mut offer, Spares::Group) {
        tracks.read(mid);
    }
    tracks.confirm();
    (tracks, offer)
}

#[test]
fn a_track_is_routed_once_negotiated_and_read() {
    let mut tracks = OutgoingTracks::default();
    tracks.open(user(2));
    tracks.open(user(2));
    assert!(tracks.lacks_tracks());
    let mut offer = FakeOffer::default();
    let given = tracks.plan(&mut offer, Spares::Group);
    assert_eq!(given, vec![(user(2), mid(1))]);
    assert!(!tracks.lacks_tracks());
    tracks.confirm();
    assert_eq!(carrier(&mut tracks, user(2)), None);
    tracks.read(mid(1));
    assert_eq!(carrier(&mut tracks, user(2)), Some(mid(1)));
    assert_eq!(carrier(&mut tracks, user(3)), None);
}

#[test]
fn tracks_are_added_by_groups_of_eight() {
    let (mut tracks, mut offer) = serving(3);
    assert_eq!(offer.added, 8);
    (4..=8).for_each(|id| tracks.open(user(id)));
    let given = tracks.assign();
    assert_eq!(given.len(), 5);
    assert!(!tracks.lacks_tracks());
    tracks.open(user(9));
    assert_eq!(tracks.assign(), vec![]);
    assert!(tracks.lacks_tracks());
    let given = tracks.plan(&mut offer, Spares::Group);
    assert_eq!(given, vec![(user(9), mid(9))]);
    assert_eq!(offer.added, 16);
}

#[test]
fn an_offer_without_spares_adds_only_the_missing_tracks() {
    let mut tracks = OutgoingTracks::default();
    tracks.open(user(1));
    let mut offer = FakeOffer::default();
    tracks.plan(&mut offer, Spares::None);
    assert_eq!(offer.added, 1);
}

#[test]
fn a_newcomer_takes_the_track_of_whoever_left() {
    let (mut tracks, _) = serving(8);
    tracks.release(user(3));
    assert_eq!(carrier(&mut tracks, user(3)), None);
    tracks.open(user(9));
    assert_eq!(tracks.assign(), vec![(user(9), mid(3))]);
    assert!(!tracks.lacks_tracks());
    // The client may still give this track to the previous occupant.
    assert_eq!(carrier(&mut tracks, user(9)), None);
    tracks.read(mid(3));
    assert_eq!(carrier(&mut tracks, user(9)), Some(mid(3)));
}

/// Two changes of occupant before the client reads the first one: only the
/// last reading opens the route.
#[test]
fn a_late_reading_does_not_open_a_track_given_again() {
    let (mut tracks, _) = serving(8);
    tracks.release(user(1));
    tracks.open(user(9));
    assert_eq!(tracks.assign(), vec![(user(9), mid(1))]);
    tracks.release(user(9));
    tracks.open(user(10));
    assert_eq!(tracks.assign(), vec![(user(10), mid(1))]);
    tracks.read(mid(1));
    assert_eq!(carrier(&mut tracks, user(10)), None);
    tracks.read(mid(1));
    assert_eq!(carrier(&mut tracks, user(10)), Some(mid(1)));
}

#[test]
fn the_track_at_rest_for_the_longest_is_given_first() {
    let (mut tracks, _) = serving(8);
    for id in [5, 2, 7] {
        tracks.release(user(id));
    }
    tracks.open(user(9));
    tracks.open(user(10));
    assert_eq!(tracks.assign(), vec![(user(9), mid(5)), (user(10), mid(2))]);
}

#[test]
fn departure_before_negotiation_needs_no_offer() {
    let mut tracks = OutgoingTracks::default();
    tracks.open(user(2));
    tracks.release(user(2));
    assert!(!tracks.lacks_tracks());
}

#[test]
fn a_track_freed_during_the_offer_serves_the_next_arrival() {
    let mut tracks = OutgoingTracks::default();
    tracks.open(user(2));
    let mut offer = FakeOffer::default();
    tracks.plan(&mut offer, Spares::None);
    tracks.release(user(2));
    tracks.open(user(3));
    // Not negotiated yet.
    assert_eq!(tracks.assign(), vec![]);
    tracks.confirm();
    assert_eq!(tracks.assign(), vec![(user(3), mid(1))]);
}

#[test]
fn rollback_makes_the_occupants_wait_again() {
    let mut tracks = OutgoingTracks::default();
    tracks.open(user(2));
    let mut offer = FakeOffer::default();
    tracks.plan(&mut offer, Spares::Group);
    tracks.open(user(3));
    tracks.rollback();
    assert!(tracks.lacks_tracks());
    let given = tracks.plan(&mut offer, Spares::Group);
    assert_eq!(given, vec![(user(2), mid(9)), (user(3), mid(10))]);
}
