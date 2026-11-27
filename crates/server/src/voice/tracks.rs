//! Pistes sortantes d'un participant : une par autre membre du canal, qui
//! porte sa voix. Logique pure de négociation, sans `Rtc` ni réseau ;
//! c'est la table de routage « qui → qui » vue depuis un auditeur.

use disvoice_protocol::UserId;
use str0m::media::Mid;

/// Étape d'une piste sortante.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stage {
    /// À ajouter à la prochaine offre.
    ToOpen,
    /// Ajoutée dans l'offre en attente de réponse.
    Opening(Mid),
    /// Négociée : les trames de la source y sont relayées.
    Open(Mid),
    /// À retirer à la prochaine offre.
    ToStop(Mid),
    /// Retirée dans l'offre en attente de réponse.
    Stopping(Mid),
}

#[derive(Debug, Clone, Copy)]
struct Track {
    source: UserId,
    stage: Stage,
}

/// Changements à porter dans une offre SDP.
pub(crate) trait OfferBuilder {
    /// Ajoute une piste audio en envoi pour `source` ; rend son `mid`.
    fn add_track(&mut self, source: UserId) -> Mid;
    /// Retire la piste `mid`.
    fn stop_track(&mut self, mid: Mid);
}

/// Pistes sortantes d'un participant.
#[derive(Debug, Default)]
pub(crate) struct OutgoingTracks {
    tracks: Vec<Track>,
}

impl OutgoingTracks {
    /// Demande une piste pour la voix de `source`.
    pub(crate) fn open(&mut self, source: UserId) {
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

    /// Retire la piste de `source` (il a quitté le canal).
    pub(crate) fn stop(&mut self, source: UserId) {
        self.tracks
            .retain(|track| !(track.source == source && track.stage == Stage::ToOpen));
        for track in self.tracks.iter_mut().filter(|t| t.source == source) {
            if let Stage::Opening(mid) | Stage::Open(mid) = track.stage {
                track.stage = Stage::ToStop(mid);
            }
        }
    }

    /// Reste-t-il des changements à négocier ?
    pub(crate) fn has_changes(&self) -> bool {
        self.tracks
            .iter()
            .any(|track| matches!(track.stage, Stage::ToOpen | Stage::ToStop(_)))
    }

    /// Porte les changements en attente dans une offre ; rend les pistes
    /// ajoutées (source, `mid`) pour les annoncer par `voice_track`.
    pub(crate) fn plan(&mut self, offer: &mut impl OfferBuilder) -> Vec<(UserId, Mid)> {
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

    /// Le client a accepté l'offre.
    pub(crate) fn confirm(&mut self) {
        self.tracks
            .retain(|track| !matches!(track.stage, Stage::Stopping(_)));
        for track in &mut self.tracks {
            if let Stage::Opening(mid) = track.stage {
                track.stage = Stage::Open(mid);
            }
        }
    }

    /// L'offre a été abandonnée : ses changements seront renégociés.
    pub(crate) fn rollback(&mut self) {
        for track in &mut self.tracks {
            track.stage = match track.stage {
                Stage::Opening(_) => Stage::ToOpen,
                Stage::Stopping(mid) => Stage::ToStop(mid),
                other => other,
            };
        }
    }

    /// Piste négociée qui porte la voix de `source`.
    pub(crate) fn route(&self, source: UserId) -> Option<Mid> {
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
    use super::*;

    /// Offre factice : numérote les `mid` et note les retraits.
    #[derive(Default)]
    struct FakeOffer {
        next: u32,
        stopped: Vec<Mid>,
    }

    impl OfferBuilder for FakeOffer {
        fn add_track(&mut self, _: UserId) -> Mid {
            self.next += 1;
            Mid::from(self.next.to_string().as_str())
        }
        fn stop_track(&mut self, mid: Mid) {
            self.stopped.push(mid);
        }
    }

    fn user(id: u64) -> UserId {
        UserId::new(id).unwrap()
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
        // Retour du même utilisateur : nouvelle piste.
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
}
