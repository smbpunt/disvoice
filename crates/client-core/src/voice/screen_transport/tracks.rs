//! Pistes de la session `screen` : celles que l'on veut et celles déjà
//! négociées. Au plus une par genre et par sens (`docs/PROTOCOL.md`,
//! « Contenu accepté ») ; une piste n'est jamais retirée : elle reste muette
//! quand on ne partage ou ne regarde plus.

use disvoice_protocol::ShareAudio;
use str0m::media::{Direction, MediaKind, Mid};

/// Pistes voulues dans la session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct ScreenTracks {
    /// Partage émis : vidéo, et son selon l'annonce.
    send: Option<ShareAudio>,
    /// Partage regardé : une piste vidéo et une piste audio en réception.
    watch: bool,
}

impl ScreenTracks {
    /// Pistes d'un partageur : vidéo, et son s'il est annoncé.
    pub(crate) fn sharing(audio: ShareAudio) -> Self {
        Self {
            send: Some(audio),
            watch: false,
        }
    }

    /// Pistes d'un spectateur.
    pub(crate) fn watching() -> Self {
        Self {
            send: None,
            watch: true,
        }
    }

    /// Réunion de deux ensembles de pistes.
    pub(crate) fn union(self, other: Self) -> Self {
        let send = match (self.send, other.send) {
            (Some(ShareAudio::WithAudio), _) | (_, Some(ShareAudio::WithAudio)) => {
                Some(ShareAudio::WithAudio)
            }
            (Some(ShareAudio::Silent), _) | (_, Some(ShareAudio::Silent)) => {
                Some(ShareAudio::Silent)
            }
            (None, None) => None,
        };
        Self {
            send,
            watch: self.watch || other.watch,
        }
    }

    fn wants(self) -> [(MediaKind, Direction, bool); 4] {
        [
            (MediaKind::Video, Direction::SendOnly, self.send.is_some()),
            (
                MediaKind::Audio,
                Direction::SendOnly,
                self.send == Some(ShareAudio::WithAudio),
            ),
            (MediaKind::Video, Direction::RecvOnly, self.watch),
            (MediaKind::Audio, Direction::RecvOnly, self.watch),
        ]
    }
}

/// Pistes négociées (ou en cours de négociation).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Mids {
    pub(crate) video_out: Option<Mid>,
    pub(crate) audio_out: Option<Mid>,
    pub(crate) video_in: Option<Mid>,
    pub(crate) audio_in: Option<Mid>,
}

impl Mids {
    fn slot(&mut self, kind: MediaKind, direction: Direction) -> Option<&mut Option<Mid>> {
        match (kind, direction) {
            (MediaKind::Video, Direction::SendOnly) => Some(&mut self.video_out),
            (MediaKind::Audio, Direction::SendOnly) => Some(&mut self.audio_out),
            (MediaKind::Video, Direction::RecvOnly) => Some(&mut self.video_in),
            (MediaKind::Audio, Direction::RecvOnly) => Some(&mut self.audio_in),
            (_, Direction::SendRecv | Direction::Inactive) => None,
        }
    }

    /// Pistes voulues qui n'existent pas encore.
    fn missing(&self, wanted: ScreenTracks) -> Vec<(MediaKind, Direction)> {
        let mut known = self.clone();
        wanted
            .wants()
            .into_iter()
            .filter(|(kind, direction, wanted)| {
                *wanted
                    && known
                        .slot(*kind, *direction)
                        .is_some_and(|slot| slot.is_none())
            })
            .map(|(kind, direction, _)| (kind, direction))
            .collect()
    }

    /// Note la piste ajoutée.
    fn assign(&mut self, kind: MediaKind, direction: Direction, mid: Mid) {
        if let Some(slot) = self.slot(kind, direction) {
            *slot = Some(mid);
        }
    }

    /// Pistes que ces lignes couvrent entièrement.
    fn covered(&self) -> ScreenTracks {
        let send = self.video_out.map(|_| {
            if self.audio_out.is_some() {
                ShareAudio::WithAudio
            } else {
                ShareAudio::Silent
            }
        });
        ScreenTracks {
            send,
            watch: self.video_in.is_some() && self.audio_in.is_some(),
        }
    }
}

/// Offre partie, sans réponse encore.
#[derive(Debug, Clone, PartialEq, Eq)]
struct PendingOffer {
    /// Pistes négociées si la réponse est acceptée.
    mids: Mids,
    /// Pistes voulues depuis : elles partiront avec l'offre suivante.
    queued: ScreenTracks,
}

/// Négociation des pistes de la session, logique pure : une seule offre à
/// la fois ; une offre refusée par le serveur, ou dont la réponse est
/// inacceptable, est oubliée sans bloquer la suivante.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Negotiation {
    /// Pistes voulues, offertes ou à offrir.
    wanted: ScreenTracks,
    /// Pistes négociées (réponse acceptée).
    negotiated: Mids,
    pending: Option<PendingOffer>,
}

impl Negotiation {
    /// Ajoute aux pistes voulues ; rend celles à offrir maintenant. Rien
    /// tant qu'une offre attend sa réponse : elles partiront avec la
    /// suivante.
    pub(crate) fn want(&mut self, tracks: ScreenTracks) -> Vec<(MediaKind, Direction)> {
        if let Some(pending) = &mut self.pending {
            pending.queued = pending.queued.union(tracks);
            return Vec::new();
        }
        self.wanted = self.wanted.union(tracks);
        self.negotiated.missing(self.wanted)
    }

    /// L'offre qui ajoute ces pistes part.
    pub(crate) fn offered(&mut self, added: &[(MediaKind, Direction, Mid)]) {
        let mut mids = self.negotiated.clone();
        for (kind, direction, mid) in added {
            mids.assign(*kind, *direction, *mid);
        }
        self.pending = Some(PendingOffer {
            mids,
            queued: ScreenTracks::default(),
        });
    }

    /// Réponse acceptée : ses pistes sont négociées. Rend les pistes
    /// voulues pendant l'attente, à redemander par [`Self::want`].
    pub(crate) fn answered(&mut self) -> ScreenTracks {
        let Some(pending) = self.pending.take() else {
            return ScreenTracks::default();
        };
        self.negotiated = pending.mids;
        pending.queued
    }

    /// Offre refusée par le serveur, ou réponse inacceptable : les pistes
    /// qu'elle ajoutait ne sont plus voulues (une nouvelle demande les
    /// refera offrir). Rend les pistes voulues pendant l'attente, à
    /// redemander par [`Self::want`].
    pub(crate) fn refused(&mut self) -> ScreenTracks {
        let queued = self
            .pending
            .take()
            .map_or_else(ScreenTracks::default, |pending| pending.queued);
        self.wanted = self.negotiated.covered();
        queued
    }

    /// Pistes négociées : seules celles-ci portent du média.
    pub(crate) fn mids(&self) -> &Mids {
        &self.negotiated
    }

    /// La vidéo émise peut-elle partir ? Seulement sur une session établie
    /// et une piste négociée : avant, str0m perdrait l'image en silence.
    pub(crate) fn can_send_video(&self, connected: bool) -> bool {
        connected && self.negotiated.video_out.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_missing_tracks_are_offered() {
        let mut mids = Mids::default();
        let silent = ScreenTracks::sharing(ShareAudio::Silent);
        assert_eq!(
            mids.missing(silent),
            [(MediaKind::Video, Direction::SendOnly)]
        );
        mids.assign(MediaKind::Video, Direction::SendOnly, Mid::from("0"));
        assert!(mids.missing(silent).is_empty());
        // Le partageur se met à regarder : seules les pistes de réception.
        let both = silent.union(ScreenTracks::watching());
        assert_eq!(
            mids.missing(both),
            [
                (MediaKind::Video, Direction::RecvOnly),
                (MediaKind::Audio, Direction::RecvOnly)
            ]
        );
        // Le son l'emporte sur le silence dans la réunion.
        let loud = ScreenTracks::sharing(ShareAudio::WithAudio);
        assert_eq!(silent.union(loud), loud);
        assert_eq!(
            mids.missing(loud),
            [(MediaKind::Audio, Direction::SendOnly)]
        );
    }

    fn mid(name: &str) -> Mid {
        Mid::from(name)
    }

    /// Offre les pistes rendues par `want`, numérotées à partir de `first`.
    fn offer(negotiation: &mut Negotiation, tracks: ScreenTracks, first: u8) -> usize {
        let added: Vec<_> = negotiation
            .want(tracks)
            .into_iter()
            .zip(first..)
            .map(|((kind, direction), index)| (kind, direction, mid(&index.to_string())))
            .collect();
        if !added.is_empty() {
            negotiation.offered(&added);
        }
        added.len()
    }

    #[test]
    fn a_track_wanted_while_an_offer_waits_leaves_with_the_next_one() {
        let mut negotiation = Negotiation::default();
        assert_eq!(offer(&mut negotiation, ScreenTracks::watching(), 0), 2);
        // Le partage demandé pendant l'attente ne part pas encore.
        let sharing = ScreenTracks::sharing(ShareAudio::WithAudio);
        assert_eq!(offer(&mut negotiation, sharing, 2), 0);
        assert!(negotiation.pending.is_some());
        assert!(!negotiation.can_send_video(true));
        // La réponse le rend : il part dans l'offre suivante.
        let queued = negotiation.answered();
        assert_eq!(queued, sharing);
        assert_eq!(negotiation.mids().video_in, Some(mid("0")));
        assert_eq!(offer(&mut negotiation, queued, 2), 2);
        // Pas de vidéo émise avant la réponse, ni avant la connexion.
        assert!(!negotiation.can_send_video(true));
        negotiation.answered();
        assert!(!negotiation.can_send_video(false));
        assert!(negotiation.can_send_video(true));
        assert_eq!(offer(&mut negotiation, ScreenTracks::default(), 4), 0);
    }

    #[test]
    fn a_refused_offer_does_not_block_the_next_one() {
        let mut negotiation = Negotiation::default();
        assert_eq!(offer(&mut negotiation, ScreenTracks::watching(), 0), 2);
        // Refusée (le partage regardé s'est arrêté avant l'offre) : rien
        // n'est négocié, rien n'attend plus, et la piste n'est plus voulue.
        assert_eq!(negotiation.refused(), ScreenTracks::default());
        assert!(negotiation.pending.is_none());
        assert_eq!(negotiation.mids(), &Mids::default());
        assert_eq!(offer(&mut negotiation, ScreenTracks::default(), 2), 0);
        // Un nouveau visionnage repart d'une offre.
        assert_eq!(offer(&mut negotiation, ScreenTracks::watching(), 2), 2);
        negotiation.answered();
        assert!(negotiation.mids().video_in.is_some());
    }

    #[test]
    fn a_refusal_keeps_what_was_negotiated_and_what_was_wanted_since() {
        let mut negotiation = Negotiation::default();
        let silent = ScreenTracks::sharing(ShareAudio::Silent);
        offer(&mut negotiation, silent, 0);
        negotiation.answered();
        // Le partageur se met à regarder ; pendant l'attente, il demande le
        // son de son partage.
        assert_eq!(offer(&mut negotiation, ScreenTracks::watching(), 1), 2);
        let loud = ScreenTracks::sharing(ShareAudio::WithAudio);
        assert_eq!(offer(&mut negotiation, loud, 3), 0);
        let queued = negotiation.refused();
        assert_eq!(queued, loud);
        assert_eq!(negotiation.mids().video_out, Some(mid("0")));
        assert_eq!(negotiation.mids().video_in, None);
        // Seul le son repart ; regarder sera redemandé à part.
        assert_eq!(
            negotiation.want(queued),
            [(MediaKind::Audio, Direction::SendOnly)]
        );
    }
}
