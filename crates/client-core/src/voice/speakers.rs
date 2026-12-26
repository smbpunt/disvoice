//! Whose voice each received track carries. The server gives the track of a
//! member who left to the next one, and says so by `voice_track` alone. Pure
//! type: the instants are given by the caller.
//!
//! The server sends the voice of the newcomer once it knows this client has
//! read the `voice_track`. What arrives just after the change is therefore
//! what remains of the previous occupant, late on the network or held behind
//! a lost packet: it is dropped rather than given to the newcomer.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use disvoice_protocol::UserId;
use str0m::media::Mid;

/// How long the late frames of the previous occupant may still arrive.
const DRAIN: Duration = Duration::from_millis(200);

#[derive(Debug, Clone, Copy)]
struct Occupant {
    user: UserId,
    /// Arrival from which a frame is theirs; `None`: the track carried nobody
    /// else just before them.
    since: Option<Instant>,
}

/// Speaker of each track.
#[derive(Debug, Default)]
pub(super) struct Speakers {
    occupants: HashMap<Mid, Occupant>,
}

impl Speakers {
    /// From `now` on, the track `mid` carries the voice of `user`.
    pub(super) fn assign(&mut self, mid: Mid, user: UserId, now: Instant) {
        let previous = self.occupants.get(&mid).map(|occupant| occupant.user);
        let since = previous.is_some_and(|previous| previous != user);
        let since = since.then(|| now + DRAIN);
        self.occupants.insert(mid, Occupant { user, since });
    }

    /// Speaker of a frame of `mid` whose packet arrived at `arrival`; `None`
    /// if nobody can be named for sure.
    pub(super) fn speaker_of(&self, mid: Mid, arrival: Instant) -> Option<UserId> {
        let occupant = self.occupants.get(&mid)?;
        let theirs = occupant.since.is_none_or(|since| arrival >= since);
        theirs.then_some(occupant.user)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LATE: Duration = Duration::from_millis(150);

    fn user(id: u64) -> UserId {
        UserId::new(id).unwrap()
    }

    #[test]
    fn a_new_track_is_heard_at_once() {
        let (mid, start) = (Mid::from("a"), Instant::now());
        let mut speakers = Speakers::default();
        assert_eq!(speakers.speaker_of(mid, start), None);
        speakers.assign(mid, user(1), start);
        assert_eq!(speakers.speaker_of(mid, start), Some(user(1)));
        assert_eq!(speakers.speaker_of(Mid::from("b"), start), None);
    }

    #[test]
    fn late_frames_of_the_previous_occupant_are_not_given_to_the_next() {
        let (mid, start) = (Mid::from("a"), Instant::now());
        let mut speakers = Speakers::default();
        speakers.assign(mid, user(1), start);
        let change = start + Duration::from_secs(1);
        speakers.assign(mid, user(2), change);
        // Received before the change and released after it, or late.
        assert_eq!(speakers.speaker_of(mid, change - LATE), None);
        assert_eq!(speakers.speaker_of(mid, change + LATE), None);
        assert_eq!(speakers.speaker_of(mid, change + DRAIN), Some(user(2)));
    }

    #[test]
    fn a_member_back_on_their_track_is_heard_at_once() {
        let (mid, start) = (Mid::from("a"), Instant::now());
        let mut speakers = Speakers::default();
        speakers.assign(mid, user(1), start);
        speakers.assign(mid, user(1), start + LATE);
        assert_eq!(speakers.speaker_of(mid, start + LATE), Some(user(1)));
    }
}
