//! Session WebRTC str0m sur le port UDP partagé : ce qui est commun aux
//! sessions `voice` et `screen` (ICE-lite, candidat annoncé, envoi des
//! datagrammes, échéances, fermeture). Le contenu de chaque session est
//! décidé par `peer` (voix) et `screen::peer` (écran).

use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::time::Instant;

use disvoice_protocol::{ErrorCode, IceCandidateLine};
use str0m::config::CryptoProvider;
use str0m::net::{Protocol, Receive};
use str0m::{Candidate, Event, IceConnectionState, Input, Output, Rtc, RtcConfig};
use tokio::net::UdpSocket;

use super::demux::is_ice_check;
use crate::announce::Announced;

/// Candidats ICE acceptés d'un client par session : au-delà, un client
/// ferait grossir sans fin la liste des paires à vérifier.
const MAX_REMOTE_CANDIDATES: usize = 16;

/// Adresse annoncée aux clients pour le port UDP du serveur.
#[derive(Debug, Clone)]
pub(crate) struct Endpoint {
    /// Port UDP local.
    port: u16,
    /// Adresse d'écoute ; si elle n'est pas « toutes les interfaces »,
    /// c'est elle qui est annoncée.
    bind_ip: IpAddr,
    /// Adresse publique configurée (NAT, Docker), tenue à jour quand
    /// c'est un nom d'hôte : annoncée en priorité quand elle est connue.
    announced: Announced,
}

impl Endpoint {
    /// Port écoutant sur `local`, annoncé comme `announced` s'il y en a une.
    pub(crate) fn new(local: SocketAddr, announced: Announced) -> Self {
        Self {
            port: local.port(),
            bind_ip: local.ip(),
            announced,
        }
    }

    /// Candidat annoncé à un client qui joint le serveur par `local_ip` :
    /// l'adresse publique configurée, sinon l'adresse d'écoute, sinon (écoute
    /// sur toutes les interfaces) celle par laquelle il nous a joints.
    pub(crate) fn candidate_for(&self, local_ip: IpAddr) -> SocketAddr {
        if let Some(announced) = *self.announced.borrow() {
            return announced;
        }
        let ip = if self.bind_ip.is_unspecified() {
            local_ip
        } else {
            self.bind_ip
        };
        SocketAddr::new(ip, self.port)
    }
}

/// Session str0m d'un participant, en ICE-lite, avec un seul candidat.
pub(crate) struct Link {
    rtc: Rtc,
    candidate: SocketAddr,
    deadline: Instant,
    /// `ufrag` ICE local, qui route le premier paquet STUN d'une adresse.
    ufrag: String,
    remote_candidates: usize,
}

impl Link {
    /// Session neuve sur cette configuration de codecs, annonçant
    /// `candidate`.
    pub(crate) fn open(
        config: RtcConfig,
        crypto: &Arc<CryptoProvider>,
        candidate: SocketAddr,
        now: Instant,
    ) -> Result<Self, ErrorCode> {
        let mut rtc = config
            .set_crypto_provider(Arc::clone(crypto))
            .set_ice_lite(true)
            .build(now);
        let host = Candidate::host(candidate, "udp").map_err(|error| {
            tracing::error!("candidat ICE {candidate} refusé : {error}");
            ErrorCode::Internal
        })?;
        rtc.add_local_candidate(host);
        let ufrag = rtc.direct_api().local_ice_credentials().ufrag;
        Ok(Self {
            rtc,
            candidate,
            deadline: now,
            ufrag,
            remote_candidates: 0,
        })
    }

    /// Session str0m, pour la négociation et les pistes.
    pub(crate) fn rtc(&mut self) -> &mut Rtc {
        &mut self.rtc
    }

    /// `ufrag` ICE local courant.
    pub(crate) fn ufrag(&self) -> &str {
        &self.ufrag
    }

    /// Après une négociation : le nouveau `ufrag` local si un redémarrage
    /// ICE l'a changé, pour que le routage suive.
    pub(crate) fn renewed_ufrag(&mut self) -> Option<String> {
        let current = self.rtc.direct_api().local_ice_credentials().ufrag;
        if current == self.ufrag {
            return None;
        }
        self.ufrag.clone_from(&current);
        Some(current)
    }

    /// Ajoute un candidat ICE du client ; `invalid_state` au-delà de
    /// `MAX_REMOTE_CANDIDATES`, `malformed_message` s'il est illisible.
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

    /// Fournit un datagramme reçu à `at` depuis `source` ; rend vrai si
    /// c'est un STUN que la session accepte, intégrité vérifiée : l'adresse
    /// peut alors lui être routée (`demux`).
    pub(crate) fn receive(&mut self, at: Instant, source: SocketAddr, data: &[u8]) -> bool {
        let Ok(receive) = Receive::new(Protocol::Udp, source, self.candidate, data) else {
            return false;
        };
        let input = Input::Receive(at, receive);
        let verified = is_ice_check(data) && self.rtc.accepts(&input);
        self.handle(input);
        verified
    }

    /// Fait avancer le temps de la session.
    pub(crate) fn timeout(&mut self, now: Instant) {
        self.handle(Input::Timeout(now));
    }

    fn handle(&mut self, input: Input) {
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

    /// Vide les sorties de la session jusqu'à la prochaine échéance :
    /// envoie ses datagrammes et passe ses événements à `on_event`. Une
    /// perte d'ICE ferme la session.
    pub(crate) fn poll(&mut self, socket: &UdpSocket, mut on_event: impl FnMut(Event)) {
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
                Ok(Output::Event(Event::IceConnectionStateChange(
                    IceConnectionState::Disconnected,
                ))) => self.rtc.disconnect(),
                Ok(Output::Event(event)) => on_event(event),
                Err(error) => {
                    tracing::debug!("session WebRTC en erreur : {error}");
                    self.rtc.disconnect();
                }
            }
        }
    }

    /// Ferme la session : la fin (DTLS `close_notify`, RTCP BYE) part au
    /// prochain `poll`.
    pub(crate) fn close(&mut self) {
        if self.rtc.close().is_err() {
            self.rtc.disconnect();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::announce::fixed;

    #[test]
    fn announced_candidate_prefers_the_public_address() {
        let any: SocketAddr = "0.0.0.0:7444".parse().unwrap();
        let client_side: IpAddr = "192.168.1.10".parse().unwrap();
        assert_eq!(
            Endpoint::new(any, fixed(None)).candidate_for(client_side),
            "192.168.1.10:7444".parse().unwrap()
        );
        let bound: SocketAddr = "10.0.0.2:7444".parse().unwrap();
        assert_eq!(
            Endpoint::new(bound, fixed(None)).candidate_for(client_side),
            bound
        );
        let public: SocketAddr = "203.0.113.7:9000".parse().unwrap();
        assert_eq!(
            Endpoint::new(any, fixed(Some(public))).candidate_for(client_side),
            public
        );
    }

    #[test]
    fn candidate_follows_a_refreshed_public_address() {
        let any: SocketAddr = "0.0.0.0:7444".parse().unwrap();
        let client_side: IpAddr = "192.168.1.10".parse().unwrap();
        let (sender, announced) = tokio::sync::watch::channel(None);
        let endpoint = Endpoint::new(any, announced);
        assert_eq!(
            endpoint.candidate_for(client_side),
            "192.168.1.10:7444".parse().unwrap()
        );
        let public: SocketAddr = "198.51.100.9:7444".parse().unwrap();
        sender.send_replace(Some(public));
        assert_eq!(endpoint.candidate_for(client_side), public);
    }
}
