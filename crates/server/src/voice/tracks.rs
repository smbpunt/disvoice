//! Outgoing tracks of a participant: each other member of the channel takes
//! one, which carries their voice. Pure negotiation logic, without `Rtc` or
//! network; it is the "who → who" routing table seen from a listener.
//!
//! A track is negotiated once and lives as long as the session: whoever
//! leaves frees theirs, whoever arrives takes a free one, and only
//! `voice_track` says so. A line stopped in the SDP would never be reused,
//! and the offer would grow at each arrival up to its maximum size.

use disvoice_protocol::UserId;
use str0m::media::Mid;

use super::track_clock::TrackClock;

#[cfg(test)]
mod tests;

/// Tracks opened together, so that the next arrivals find a free one.
const TRACK_GROUP: usize = 8;

/// Stage of a track.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stage {
    /// Added in the offer awaiting an answer.
    Opening,
    /// Negotiated.
    Open,
}

#[derive(Debug, Clone, Copy)]
struct Track {
    mid: Mid,
    stage: Stage,
    /// Whose voice it carries; `None`: free.
    occupant: Option<UserId>,
    /// `voice_track` of this track that the client has not read yet. Until it
    /// has, it would give the voice of the occupant to the previous one.
    unread: usize,
    clock: TrackClock,
}

impl Track {
    /// Gives the track to `source`, which a `voice_track` will announce.
    fn give(&mut self, source: UserId) -> (UserId, Mid) {
        self.occupant = Some(source);
        self.unread += 1;
        self.clock.change_speaker();
        (source, self.mid)
    }
}

/// Tracks to add beyond those that are missing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Spares {
    /// Up to a whole group.
    Group,
    /// None: the offer would be too large.
    None,
}

/// Changes to carry in an SDP offer.
pub(crate) trait OfferBuilder {
    /// Adds an audio sending track; returns its `mid`.
    fn add_track(&mut self) -> Mid;
}

/// Outgoing tracks of a participant.
#[derive(Debug, Default)]
pub(crate) struct OutgoingTracks {
    /// The free ones are ordered by release: the one at rest for the longest
    /// is given first, so that nothing of its previous occupant remains.
    tracks: Vec<Track>,
    /// Members still without a track, in their order of arrival.
    waiting: Vec<UserId>,
}

impl OutgoingTracks {
    /// Requests a track for the voice of `source`.
    pub(crate) fn open(&mut self, source: UserId) {
        let served = self.tracks.iter().any(|t| t.occupant == Some(source));
        if !served && !self.waiting.contains(&source) {
            self.waiting.push(source);
        }
    }

    /// Frees the track of `source` (they left the channel).
    pub(crate) fn release(&mut self, source: UserId) {
        self.waiting.retain(|waiting| *waiting != source);
        let held = self.tracks.iter().position(|t| t.occupant == Some(source));
        if let Some(index) = held {
            let mut track = self.tracks.remove(index);
            track.occupant = None;
            self.tracks.push(track);
        }
    }

    /// Gives the free tracks to the waiting members; returns (source, `mid`)
    /// to announce them through `voice_track`.
    pub(crate) fn assign(&mut self) -> Vec<(UserId, Mid)> {
        let free = self
            .tracks
            .iter_mut()
            .filter(|track| track.stage == Stage::Open && track.occupant.is_none());
        // `free` first: it stops without taking a member when it runs out.
        let given: Vec<_> = free
            .zip(&self.waiting)
            .map(|(track, source)| track.give(*source))
            .collect();
        self.waiting.drain(..given.len());
        given
    }

    /// Are there members without a track, which only an offer can add?
    pub(crate) fn lacks_tracks(&self) -> bool {
        !self.waiting.is_empty()
    }

    /// Adds the missing tracks to an offer, and `spares`; returns those given
    /// to the waiting members, to announce them through `voice_track`.
    pub(crate) fn plan(
        &mut self,
        offer: &mut impl OfferBuilder,
        spares: Spares,
    ) -> Vec<(UserId, Mid)> {
        let missing = self.waiting.len();
        let count = match spares {
            Spares::Group => missing.next_multiple_of(TRACK_GROUP),
            Spares::None => missing,
        };
        let mut waiting = std::mem::take(&mut self.waiting).into_iter();
        let mut given = Vec::with_capacity(missing);
        for _ in 0..count {
            let mut track = Track {
                mid: offer.add_track(),
                stage: Stage::Opening,
                occupant: None,
                unread: 0,
                clock: TrackClock::new(),
            };
            given.extend(waiting.next().map(|source| track.give(source)));
            self.tracks.push(track);
        }
        given
    }

    /// The client accepted the offer.
    pub(crate) fn confirm(&mut self) {
        for track in &mut self.tracks {
            track.stage = Stage::Open;
        }
    }

    /// The offer was abandoned: its tracks do not exist, their occupants wait
    /// again.
    pub(crate) fn rollback(&mut self) {
        let abandoned = self
            .tracks
            .extract_if(.., |track| track.stage == Stage::Opening);
        let sources: Vec<UserId> = abandoned.filter_map(|track| track.occupant).collect();
        self.waiting.splice(..0, sources);
    }

    /// The client read a `voice_track` of `mid`.
    pub(crate) fn read(&mut self, mid: Mid) {
        if let Some(track) = self.tracks.iter_mut().find(|track| track.mid == mid) {
            track.unread = track.unread.saturating_sub(1);
        }
    }

    /// Track that carries the voice of `source`, and its clock: negotiated,
    /// and known by the client to be theirs.
    pub(crate) fn route(&mut self, source: UserId) -> Option<(Mid, &mut TrackClock)> {
        self.tracks
            .iter_mut()
            .find(|track| track.occupant == Some(source))
            .filter(|track| track.stage == Stage::Open && track.unread == 0)
            .map(|track| (track.mid, &mut track.clock))
    }
}
