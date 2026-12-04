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
    pub(crate) fn missing(&self, wanted: ScreenTracks) -> Vec<(MediaKind, Direction)> {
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
    pub(crate) fn assign(&mut self, kind: MediaKind, direction: Direction, mid: Mid) {
        if let Some(slot) = self.slot(kind, direction) {
            *slot = Some(mid);
        }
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
}
