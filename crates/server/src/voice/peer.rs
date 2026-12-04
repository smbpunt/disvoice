//! Session WebRTC vocale d'un participant, autour d'un `Link` str0m. Le
//! serveur est en ICE-lite, ne propose que l'Opus, reçoit une piste du
//! client et lui envoie une piste par autre membre du canal.

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Instant;

use disvoice_protocol::{
    ErrorCode, IceCandidateLine, MediaId, MediaSession, SessionDescription, UserId,
};
use str0m::change::SdpPendingOffer;
use str0m::config::CryptoProvider;
use str0m::media::{Direction, MediaData, Mid};
use str0m::{Event, Rtc};
use tokio::net::UdpSocket;

use super::link::Link;
use super::sdp::{SdpChanges, parse_answer, parse_offer};
use super::tracks::OutgoingTracks;
use crate::throttle::{Throttle, ThrottlePolicy};

/// Taille maximale d'une trame relayée : une trame Opus fait au plus
/// 1275 octets (RFC 6716) ; au-delà, le paquet est ignoré.
pub(crate) const MAX_FRAME_BYTES: usize = 1275;

/// Une trame reçue du client est-elle à relayer ? Seulement sur sa piste
/// d'émission, d'une taille d'Opus valide, et s'il n'est pas coupé par un
/// admin (F108).
fn admits_frame(muted: bool, on_incoming_track: bool, length: usize) -> bool {
    !muted && on_incoming_track && length <= MAX_FRAME_BYTES
}

/// Offre du serveur prête à partir, et les pistes qu'elle ajoute.
pub(crate) struct Renegotiation {
    /// Pistes ajoutées : (locuteur, `mid`), annoncées par `voice_track`.
    pub(crate) added: Vec<(UserId, MediaId)>,
    /// Offre SDP.
    pub(crate) sdp: SessionDescription,
}

/// Session WebRTC d'un participant.
pub(crate) struct Peer {
    link: Link,
    incoming: Option<Mid>,
    tracks: OutgoingTracks,
    pending: Option<SdpPendingOffer>,
    media: Throttle,
    /// Micro coupé par un admin (F108) : ses trames sont jetées ici, avant
    /// tout relais, quoi que fasse le client.
    muted: bool,
}

impl Peer {
    /// Ouvre la session sur l'offre initiale du client ; rend la réponse.
    /// `candidate` : adresse du port UDP vue par le client.
    pub(crate) fn open(
        crypto: &Arc<CryptoProvider>,
        candidate: SocketAddr,
        offer: &str,
        now: Instant,
    ) -> Result<(Self, SessionDescription), ErrorCode> {
        let config = Rtc::builder().clear_codecs().enable_opus(true, false);
        let mut peer = Self {
            link: Link::open(config, crypto, candidate, now)?,
            incoming: None,
            tracks: OutgoingTracks::default(),
            pending: None,
            media: Throttle::new(ThrottlePolicy::MEDIA, now),
            muted: false,
        };
        let answer = peer.accept_offer(offer)?;
        Ok((peer, answer))
    }

    /// Accepte une offre du client ; rend la réponse. Une offre du serveur
    /// encore sans réponse est abandonnée et sera refaite.
    pub(crate) fn accept_offer(&mut self, sdp: &str) -> Result<SessionDescription, ErrorCode> {
        let offer = parse_offer(MediaSession::Voice, sdp)?;
        if self.pending.take().is_some() {
            self.tracks.rollback();
        }
        let answer = self
            .link
            .rtc()
            .sdp_api()
            .accept_offer(offer)
            .map_err(|_| ErrorCode::InvalidState)?;
        SessionDescription::new(answer.to_sdp_string()).map_err(crate::net::internal)
    }

    /// Accepte la réponse du client à l'offre du serveur.
    pub(crate) fn accept_answer(&mut self, sdp: &str) -> Result<(), ErrorCode> {
        let answer = parse_answer(sdp)?;
        let pending = self.pending.take().ok_or(ErrorCode::InvalidState)?;
        match self.link.rtc().sdp_api().accept_answer(pending, answer) {
            Ok(()) => {
                self.tracks.confirm();
                Ok(())
            }
            Err(_) => {
                self.tracks.rollback();
                Err(ErrorCode::InvalidState)
            }
        }
    }

    /// Ajoute un candidat ICE du client (au plus 16 par session).
    pub(crate) fn add_remote_candidate(
        &mut self,
        line: &IceCandidateLine,
    ) -> Result<(), ErrorCode> {
        self.link.add_remote_candidate(line)
    }

    /// Coupe ou rétablit la voix du participant (F108).
    pub(crate) fn set_muted(&mut self, muted: bool) {
        self.muted = muted;
    }

    /// Pistes sortantes, à ouvrir ou fermer quand le canal change.
    pub(crate) fn tracks_mut(&mut self) -> &mut OutgoingTracks {
        &mut self.tracks
    }

    /// Prépare une offre si des pistes sont à négocier et qu'aucune offre
    /// n'attend déjà de réponse.
    pub(crate) fn renegotiate(&mut self) -> Option<Renegotiation> {
        if self.pending.is_some() || !self.tracks.has_changes() {
            return None;
        }
        let mut changes = SdpChanges(self.link.rtc().sdp_api());
        let added = self.tracks.plan(&mut changes);
        let Some((offer, pending)) = changes.0.apply() else {
            // Changements appliqués sans négociation.
            self.tracks.confirm();
            return None;
        };
        let sdp = match SessionDescription::new(offer.to_sdp_string()) {
            Ok(sdp) => sdp,
            Err(error) => {
                // Offre hors bornes (canal trop peuplé) : abandonnée, ce qui
                // l'annule côté str0m ; elle sera retentée au prochain
                // changement du canal.
                tracing::error!("offre SDP non envoyée : {error}");
                self.tracks.rollback();
                return None;
            }
        };
        self.pending = Some(pending);
        let added = added
            .into_iter()
            .filter_map(|(source, mid)| Some((source, MediaId::new(mid.to_string()).ok()?)))
            .collect();
        Some(Renegotiation { added, sdp })
    }

    /// Session str0m partagée avec la boucle de la tâche (réception,
    /// échéances, `ufrag`).
    pub(crate) fn link(&mut self) -> &mut Link {
        &mut self.link
    }

    /// Prochaine échéance de la session.
    pub(crate) fn deadline(&self) -> Instant {
        self.link.deadline()
    }

    /// La session est-elle encore utilisable ?
    pub(crate) fn is_alive(&self) -> bool {
        self.link.is_alive()
    }

    /// Vide les sorties de la session : envoie ses datagrammes et rend les
    /// trames reçues du client, jusqu'à la prochaine échéance.
    pub(crate) fn poll(&mut self, socket: &UdpSocket, frames: &mut Vec<MediaData>) {
        let Self {
            link,
            incoming,
            media,
            muted,
            ..
        } = self;
        link.poll(socket, |event| match event {
            Event::MediaAdded(added) => {
                let receiving =
                    matches!(added.direction, Direction::RecvOnly | Direction::SendRecv);
                if receiving && incoming.is_none() {
                    *incoming = Some(added.mid);
                }
            }
            Event::MediaData(data)
                if admits_frame(*muted, Some(data.mid) == *incoming, data.data.len())
                    && media.try_admit(data.network_time) =>
            {
                frames.push(data);
            }
            // Les autres événements (statistiques, demandes d'image clé…)
            // ne concernent pas un relais audio.
            _ => {}
        });
    }

    /// Relaie au client une trame d'un autre membre, sans la décoder ni la
    /// copier (la charge utile est partagée).
    pub(crate) fn relay(&mut self, source: UserId, frame: &MediaData) {
        let Some(mid) = self.tracks.route(source) else {
            return;
        };
        let Some(writer) = self.link.rtc().writer(mid) else {
            return;
        };
        let Some(pt) = writer.match_params(frame.params) else {
            return;
        };
        let payload = Arc::clone(&frame.data);
        if let Err(error) = writer.write(pt, frame.network_time, frame.time, payload) {
            tracing::debug!("relais vers la piste {mid} impossible : {error}");
        }
    }

    /// Ferme la session.
    pub(crate) fn close(&mut self) {
        self.link.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// F108 : la voix d'un utilisateur coupé est jetée avant le relais.
    #[test]
    fn muted_frames_are_dropped_before_relay() {
        assert!(admits_frame(false, true, 100));
        assert!(!admits_frame(true, true, 100));
        assert!(!admits_frame(false, false, 100));
        assert!(!admits_frame(false, true, MAX_FRAME_BYTES + 1));
    }
}
