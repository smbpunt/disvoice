//! Outgoing tracks of a participant: one per other member of the channel, which
//! carries their voice, and one for the music of the channel. Pure negotiation
//! logic, without `Rtc` or network; it is the "who → who" routing table seen from a listener.

use disvoice_protocol::TrackSource;
use str0m::media::Mid;

/// Stage of an outgoing track.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stage {
    /// To add to the next offer.
    ToOpen,
    /// Added in the offer awaiting an answer.
    Opening(Mid),
    /// Negotiated: the frames of the source are relayed there.
    Open(Mid),
    /// To remove at the next offer.
    ToStop(Mid),
    /// Removed in the offer awaiting an answer.
    Stopping(Mid),
}

#[derive(Debug, Clone, Copy)]
struct Track {
    source: TrackSource,
    stage: Stage,
}

/// Changes to carry in an SDP offer.
pub(crate) trait OfferBuilder {
    /// Adds an audio sending track for `source`; returns its `mid`.
    fn add_track(&mut self, source: TrackSource) -> Mid;
    /// Removes track `mid`.
    fn stop_track(&mut self, mid: Mid);
}

/// Outgoing tracks of a participant.
#[derive(Debug, Default)]
pub(crate) struct OutgoingTracks {
    tracks: Vec<Track>,
}

impl OutgoingTracks {
    /// Requests a track for the sound of `source`.
    pub(crate) fn open(&mut self, source: TrackSource) {
        let wanted = self.tracks.iter().any(|track| {
            track.source == source
                && matches!(
                    track.stage,
                    Stage::ToOpen | Stage::Opening(_) | Stage::Open(_)
                )
        });
        if !wanted {
            self.tracks.push(Track {
                source,
                stage: Stage::ToOpen,
            });
        }
    }

    /// Removes the track of `source` (they left the channel).
    pub(crate) fn stop(&mut self, source: TrackSource) {
        self.tracks
            .retain(|track| !(track.source == source && track.stage == Stage::ToOpen));
        for track in self.tracks.iter_mut().filter(|t| t.source == source) {
            if let Stage::Opening(mid) | Stage::Open(mid) = track.stage {
                track.stage = Stage::ToStop(mid);
            }
        }
    }

    /// Are there changes left to negotiate?
    pub(crate) fn has_changes(&self) -> bool {
        self.tracks
            .iter()
            .any(|track| matches!(track.stage, Stage::ToOpen | Stage::ToStop(_)))
    }

    /// Carries the pending changes in an offer; returns the added
    /// tracks (source, `mid`) to announce them through `voice_track`.
    pub(crate) fn plan(&mut self, offer: &mut impl OfferBuilder) -> Vec<(TrackSource, Mid)> {
        let mut added = Vec::new();
        for track in &mut self.tracks {
            match track.stage {
                Stage::ToOpen => {
                    let mid = offer.add_track(track.source);
                    track.stage = Stage::Opening(mid);
                    added.push((track.source, mid));
                }
                Stage::ToStop(mid) => {
                    offer.stop_track(mid);
                    track.stage = Stage::Stopping(mid);
                }
                Stage::Opening(_) | Stage::Open(_) | Stage::Stopping(_) => {}
            }
        }
        added
    }

    /// The client accepted the offer.
    pub(crate) fn confirm(&mut self) {
        self.tracks
            .retain(|track| !matches!(track.stage, Stage::Stopping(_)));
        for track in &mut self.tracks {
            if let Stage::Opening(mid) = track.stage {
                track.stage = Stage::Open(mid);
            }
        }
    }

    /// The offer was abandoned: its changes will be renegotiated.
    pub(crate) fn rollback(&mut self) {
        for track in &mut self.tracks {
            track.stage = match track.stage {
                Stage::Opening(_) => Stage::ToOpen,
                Stage::Stopping(mid) => Stage::ToStop(mid),
                other => other,
            };
        }
    }

    /// Negotiated track that carries the sound of `source`.
    pub(crate) fn route(&self, source: TrackSource) -> Option<Mid> {
        self.tracks.iter().find_map(|track| match track.stage {
            Stage::Open(mid) if track.source == source => Some(mid),
            Stage::Open(_)
            | Stage::ToOpen
            | Stage::Opening(_)
            | Stage::ToStop(_)
            | Stage::Stopping(_) => None,
        })
    }
}

#[cfg(test)]
mod tests {
    use disvoice_protocol::UserId;

    use super::*;

    /// Fake offer: numbers the `mid`s and notes the removals.
    #[derive(Default)]
    struct FakeOffer {
        next: u32,
        stopped: Vec<Mid>,
    }

    impl OfferBuilder for FakeOffer {
        fn add_track(&mut self, _: TrackSource) -> Mid {
            self.next += 1;
            Mid::from(self.next.to_string().as_str())
        }
        fn stop_track(&mut self, mid: Mid) {
            self.stopped.push(mid);
        }
    }

    fn user(id: u64) -> TrackSource {
        let user_id = UserId::new(id).unwrap();
        TrackSource::Member { user_id }
    }

    #[test]
    fn track_is_routed_only_once_negotiated() {
        let mut tracks = OutgoingTracks::default();
        tracks.open(user(2));
        tracks.open(user(2));
        assert!(tracks.has_changes());
        let mut offer = FakeOffer::default();
        let added = tracks.plan(&mut offer);
        assert_eq!(added, vec![(user(2), Mid::from("1"))]);
        assert!(!tracks.has_changes());
        assert_eq!(tracks.route(user(2)), None);
        tracks.confirm();
        assert_eq!(tracks.route(user(2)), Some(Mid::from("1")));
        assert_eq!(tracks.route(user(3)), None);
    }

    #[test]
    fn departure_stops_the_track() {
        let mut tracks = OutgoingTracks::default();
        tracks.open(user(2));
        let mut offer = FakeOffer::default();
        tracks.plan(&mut offer);
        tracks.confirm();
        tracks.stop(user(2));
        assert_eq!(tracks.route(user(2)), None);
        tracks.plan(&mut offer);
        assert_eq!(offer.stopped, vec![Mid::from("1")]);
        tracks.confirm();
        assert!(!tracks.has_changes());
        // Return of the same user: new track.
        tracks.open(user(2));
        assert_eq!(tracks.plan(&mut offer), vec![(user(2), Mid::from("2"))]);
    }

    #[test]
    fn departure_before_negotiation_needs_no_offer() {
        let mut tracks = OutgoingTracks::default();
        tracks.open(user(2));
        tracks.stop(user(2));
        assert!(!tracks.has_changes());
    }

    #[test]
    fn rollback_renegotiates_pending_changes() {
        let mut tracks = OutgoingTracks::default();
        tracks.open(user(2));
        let mut offer = FakeOffer::default();
        tracks.plan(&mut offer);
        tracks.rollback();
        assert!(tracks.has_changes());
        assert_eq!(tracks.plan(&mut offer), vec![(user(2), Mid::from("2"))]);
    }

    /// F544: the music has its own track, that nobody's departure touches.
    #[test]
    fn the_music_has_a_track_of_its_own() {
        let mut tracks = OutgoingTracks::default();
        tracks.open(user(2));
        tracks.open(TrackSource::Music);
        let mut offer = FakeOffer::default();
        assert_eq!(tracks.plan(&mut offer).len(), 2);
        tracks.confirm();
        tracks.stop(user(2));
        assert_eq!(tracks.route(user(2)), None);
        assert_eq!(tracks.route(TrackSource::Music), Some(Mid::from("2")));
        // Other music: the same track.
        let _ = tracks.plan(&mut offer);
        tracks.confirm();
        tracks.open(TrackSource::Music);
        assert!(!tracks.has_changes());
    }
}
