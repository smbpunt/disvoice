//! Session WebRTC d'un participant : fine couche autour d'un `Rtc` str0m.
//! Le serveur est en ICE-lite, ne propose que l'Opus, reçoit une piste du
//! client et lui envoie une piste par autre membre du canal.

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Instant;

use disvoice_protocol::{ErrorCode, IceCandidateLine, MediaId, SessionDescription, UserId};
use str0m::change::SdpPendingOffer;
use str0m::config::CryptoProvider;
use str0m::media::{Direction, MediaData, Mid};
use str0m::{Candidate, Event, IceConnectionState, Input, Output, Rtc};
use tokio::net::UdpSocket;

use super::sdp::{SdpChanges, parse_answer, parse_offer};
use super::tracks::OutgoingTracks;
use crate::throttle::{Throttle, ThrottlePolicy};

/// Taille maximale d'une trame relayée : une trame Opus fait au plus
/// 1275 octets (RFC 6716) ; au-delà, le paquet est ignoré.
const MAX_FRAME_BYTES: usize = 1275;

/// Candidats ICE acceptés d'un client par session : au-delà, un client
/// ferait grossir sans fin la liste des paires à vérifier.
const MAX_REMOTE_CANDIDATES: usize = 16;

/// Une trame reçue du client est-elle à relayer ? Seulement sur sa piste
/// d'émission, d'une taille d'Opus valide, et s'il n'est pas coupé par un
/// admin (F108).
fn admits_frame(muted: bool, on_incoming_track: bool, length: usize) -> bool {
    !muted && on_incoming_track && length <= MAX_FRAME_BYTES
}

/// Ce qu'il faut pour ouvrir une session.
#[derive(Clone)]
pub(crate) struct PeerSetup {
    /// Fournisseur cryptographique de DTLS-SRTP.
    pub(crate) crypto: Arc<CryptoProvider>,
    /// Candidat ICE annoncé au client : adresse du port UDP vue par lui.
    pub(crate) candidate: SocketAddr,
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
    rtc: Rtc,
    candidate: SocketAddr,
    incoming: Option<Mid>,
    tracks: OutgoingTracks,
    pending: Option<SdpPendingOffer>,
    remote_candidates: usize,
    deadline: Instant,
    media: Throttle,
    /// Micro coupé par un admin (F108) : ses trames sont jetées ici, avant
    /// tout relais, quoi que fasse le client.
    muted: bool,
}

impl Peer {
    /// Ouvre la session sur l'offre initiale du client ; rend la réponse.
    pub(crate) fn open(
        setup: &PeerSetup,
        offer: &str,
        now: Instant,
    ) -> Result<(Self, SessionDescription), ErrorCode> {
        let mut rtc = Rtc::builder()
            .set_crypto_provider(Arc::clone(&setup.crypto))
            .set_ice_lite(true)
            .clear_codecs()
            .enable_opus(true, false)
            .build(now);
        let candidate = Candidate::host(setup.candidate, "udp").map_err(|error| {
            tracing::error!("candidat ICE {} refusé : {error}", setup.candidate);
            ErrorCode::Internal
        })?;
        rtc.add_local_candidate(candidate);
        let mut peer = Self {
            rtc,
            candidate: setup.candidate,
            incoming: None,
            tracks: OutgoingTracks::default(),
            pending: None,
            remote_candidates: 0,
            deadline: now,
            media: Throttle::new(ThrottlePolicy::MEDIA, now),
            muted: false,
        };
        let answer = peer.accept_offer(offer)?;
        Ok((peer, answer))
    }

    /// Accepte une offre du client ; rend la réponse. Une offre du serveur
    /// encore sans réponse est abandonnée et sera refaite.
    pub(crate) fn accept_offer(&mut self, sdp: &str) -> Result<SessionDescription, ErrorCode> {
        let offer = parse_offer(sdp)?;
        if self.pending.take().is_some() {
            self.tracks.rollback();
        }
        let answer = self
            .rtc
            .sdp_api()
            .accept_offer(offer)
            .map_err(|_| ErrorCode::InvalidState)?;
        SessionDescription::new(answer.to_sdp_string()).map_err(crate::net::internal)
    }

    /// Accepte la réponse du client à l'offre du serveur.
    pub(crate) fn accept_answer(&mut self, sdp: &str) -> Result<(), ErrorCode> {
        let answer = parse_answer(sdp)?;
        let pending = self.pending.take().ok_or(ErrorCode::InvalidState)?;
        match self.rtc.sdp_api().accept_answer(pending, answer) {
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

    /// Ajoute un candidat ICE du client ; `invalid_state` au-delà de
    /// `MAX_REMOTE_CANDIDATES`.
    pub(crate) fn add_remote_candidate(
        &mut self,
        line: &IceCandidateLine,
    ) -> Result<(), ErrorCode> {
        if self.remote_candidates >= MAX_REMOTE_CANDIDATES {
            return Err(ErrorCode::InvalidState);
        }
        let text = line.as_str();
        let text = text.strip_prefix("a=").unwrap_or(text);
        let candidate =
            Candidate::from_sdp_string(text).map_err(|_| ErrorCode::MalformedMessage)?;
        self.rtc.add_remote_candidate(candidate);
        self.remote_candidates += 1;
        Ok(())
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
        let mut changes = SdpChanges(self.rtc.sdp_api());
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

    /// Ce datagramme est-il pour cette session ?
    pub(crate) fn accepts(&self, input: &Input) -> bool {
        self.rtc.accepts(input)
    }

    /// Fournit un datagramme ou fait avancer le temps.
    pub(crate) fn handle(&mut self, mut input: Input) {
        if let Input::Receive(_, receive) = &mut input {
            receive.destination = self.candidate;
        }
        if let Err(error) = self.rtc.handle_input(input) {
            tracing::debug!("session WebRTC fermée : {error}");
            self.rtc.disconnect();
        }
    }

    /// Prochaine échéance de la session.
    pub(crate) fn deadline(&self) -> Instant {
        self.deadline
    }

    /// La session est-elle encore utilisable ?
    pub(crate) fn is_alive(&self) -> bool {
        self.rtc.is_alive()
    }

    /// Vide les sorties de la session : envoie ses datagrammes et rend les
    /// trames reçues du client, jusqu'à la prochaine échéance.
    pub(crate) fn poll(&mut self, socket: &UdpSocket, frames: &mut Vec<MediaData>) {
        while self.rtc.is_alive() {
            match self.rtc.poll_output() {
                Ok(Output::Timeout(deadline)) => {
                    self.deadline = deadline;
                    return;
                }
                Ok(Output::Transmit(transmit)) => {
                    // UDP : un datagramme perdu faute de place est acceptable.
                    let _ = socket.try_send_to(&transmit.contents, transmit.destination);
                }
                Ok(Output::Event(event)) => self.on_event(event, frames),
                Err(error) => {
                    tracing::debug!("session WebRTC en erreur : {error}");
                    self.rtc.disconnect();
                }
            }
        }
    }

    fn on_event(&mut self, event: Event, frames: &mut Vec<MediaData>) {
        match event {
            Event::MediaAdded(added) => {
                let receiving =
                    matches!(added.direction, Direction::RecvOnly | Direction::SendRecv);
                if receiving && self.incoming.is_none() {
                    self.incoming = Some(added.mid);
                }
            }
            Event::MediaData(data) => {
                if admits_frame(self.muted, Some(data.mid) == self.incoming, data.data.len())
                    && self.media.try_admit(data.network_time)
                {
                    frames.push(data);
                }
            }
            Event::IceConnectionStateChange(IceConnectionState::Disconnected) => {
                self.rtc.disconnect();
            }
            // Les autres événements (statistiques, demandes d'image clé…)
            // ne concernent pas un relais audio.
            _ => {}
        }
    }

    /// Relaie au client une trame d'un autre membre, sans la décoder ni la
    /// copier (la charge utile est partagée).
    pub(crate) fn relay(&mut self, source: UserId, frame: &MediaData) {
        let Some(mid) = self.tracks.route(source) else {
            return;
        };
        let Some(writer) = self.rtc.writer(mid) else {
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
        if self.rtc.close().is_err() {
            self.rtc.disconnect();
        }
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
