//! État du relais vocal : présence, sessions WebRTC et routage des trames.
//! Toutes les méthodes sont synchrones ; les messages à envoyer sur le
//! WebSocket sont accumulés dans `notices`, que la boucle de la tâche
//! transmet ensuite au registre des sessions. Places et modération dans
//! `seats`, partages annoncés dans `sharing`.

mod seats;
mod sharing;

use std::collections::{HashMap, HashSet, VecDeque};
use std::net::IpAddr;
use std::sync::Arc;
use std::time::Instant;

use disvoice_protocol::{
    ChannelId, ErrorCode, IceCandidateLine, MediaSession, ServerMessage, SessionDescription,
    SpeakingState, UserId,
};
use str0m::config::CryptoProvider;
use str0m::media::MediaData;
use tokio::net::UdpSocket;
use tokio::sync::mpsc;

use super::demux::{Datagram, RouteChange, RouteKey};
use super::link::Endpoint;
use super::mutes::Mutes;
use super::peer::Peer;
use super::presence::{Participant, Presence};
use super::screen::{ScreenHandle, VoiceEvent};
use super::shares::Shares;

/// Message de signalisation à envoyer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Notice {
    /// Aux connectés qui voient ce canal (F12, F25, F74).
    Channel(ChannelId, ServerMessage),
    /// Départ du vocal de cet utilisateur : aux connectés qui voient ce
    /// canal, et à lui une seule fois même s'il ne le voit plus (F136).
    Departure(ChannelId, UserId, ServerMessage),
    /// À un seul utilisateur.
    To(UserId, ServerMessage),
    /// À tous les connectés.
    Everyone(ServerMessage),
    /// Cet utilisateur vient d'être déplacé dans un canal réservé, où il
    /// est invité (F110) : avant les messages de ce canal.
    GuestEntered(UserId, ChannelId),
    /// Cet utilisateur a quitté le canal réservé où il était invité (F110).
    GuestLeft(UserId, ChannelId),
}

/// Relais vocal : un seul propriétaire, la tâche du vocal.
pub(crate) struct Relay {
    crypto: Arc<CryptoProvider>,
    /// Adresse du port UDP annoncée aux clients.
    endpoint: Endpoint,
    presence: Presence,
    /// Utilisateurs dont le micro est coupé par un admin (F108).
    mutes: Mutes,
    /// Partages annoncés et spectateurs (F118, F120).
    shares: Shares,
    peers: HashMap<UserId, Peer>,
    /// Table de routage de la boucle de réception.
    routes: mpsc::UnboundedSender<RouteChange>,
    /// Tâche de l'écran, tenue au courant des places et des partages.
    screen: ScreenHandle,
    /// Trames reçues et pas encore relayées, avec leur locuteur.
    queue: VecDeque<(UserId, MediaData)>,
    scratch: Vec<MediaData>,
    notices: Vec<Notice>,
    /// Sessions fermées dont la fin (DTLS `close_notify`, RTCP BYE) reste
    /// à envoyer : le client l'apprend aussitôt, sans attendre la perte
    /// d'ICE.
    closing: Vec<Peer>,
}

impl Relay {
    /// Relais vide ; `muted` : coupures conservées en base (F109).
    pub(crate) fn new(
        crypto: Arc<CryptoProvider>,
        endpoint: Endpoint,
        muted: HashSet<UserId>,
        routes: mpsc::UnboundedSender<RouteChange>,
        screen: ScreenHandle,
    ) -> Self {
        Self {
            crypto,
            endpoint,
            presence: Presence::default(),
            mutes: Mutes::new(muted),
            shares: Shares::default(),
            peers: HashMap::new(),
            routes,
            screen,
            queue: VecDeque::new(),
            scratch: Vec::new(),
            notices: Vec::new(),
            closing: Vec::new(),
        }
    }

    /// Messages de signalisation produits depuis le dernier appel.
    pub(crate) fn take_notices(&mut self) -> Vec<Notice> {
        std::mem::take(&mut self.notices)
    }

    /// Offre SDP du client : ouvre sa session, ou la renégocie.
    /// Seule la session qui a rejoint le canal peut négocier : une autre
    /// session doit d'abord envoyer `join_voice`.
    pub(crate) fn offer(
        &mut self,
        Participant { user, serial }: Participant,
        local_ip: IpAddr,
        sdp: &SessionDescription,
        now: Instant,
    ) -> Result<(), ErrorCode> {
        self.seat(user, serial)?;
        let answer = match self.peers.get_mut(&user) {
            Some(peer) => {
                let answer = peer.accept_offer(sdp.as_str())?;
                if let Some(ufrag) = peer.link().renewed_ufrag() {
                    self.route(RouteChange::Register(ufrag, voice_key(user)));
                }
                answer
            }
            None => self.open_peer(user, local_ip, sdp, now)?,
        };
        let answer = ServerMessage::SdpAnswer {
            session: MediaSession::Voice,
            sdp: answer,
        };
        self.notices.push(Notice::To(user, answer));
        self.renegotiate(user);
        Ok(())
    }

    fn open_peer(
        &mut self,
        user: UserId,
        local_ip: IpAddr,
        sdp: &SessionDescription,
        now: Instant,
    ) -> Result<SessionDescription, ErrorCode> {
        let candidate = self.endpoint.candidate_for(local_ip);
        let (mut peer, answer) = Peer::open(&self.crypto, candidate, sdp.as_str(), now)?;
        peer.set_muted(self.mutes.contains(user));
        for source in self.presence.listeners_of(user) {
            peer.tracks_mut().open(source);
        }
        let ufrag = peer.link().ufrag().to_owned();
        self.route(RouteChange::Register(ufrag, voice_key(user)));
        self.peers.insert(user, peer);
        Ok(answer)
    }

    /// Transmet un changement de routage à la boucle de réception.
    pub(super) fn route(&self, change: RouteChange) {
        // Boucle arrêtée : le serveur s'arrête, plus rien à router.
        let _ = self.routes.send(change);
    }

    /// Tient la tâche de l'écran au courant des places et des partages.
    pub(super) fn tell_screen(&self, event: VoiceEvent) {
        self.screen.notify(event);
    }

    /// Réponse du client à une offre du serveur.
    /// Même refusée, la réponse relance la négociation des pistes en
    /// attente, pour qu'aucune ne reste bloquée.
    pub(crate) fn answer(
        &mut self,
        Participant { user, serial }: Participant,
        sdp: &SessionDescription,
    ) -> Result<(), ErrorCode> {
        let result = self.peer_of(user, serial)?.accept_answer(sdp.as_str());
        self.renegotiate(user);
        result
    }

    /// Candidat ICE du client.
    pub(crate) fn candidate(
        &mut self,
        Participant { user, serial }: Participant,
        line: &IceCandidateLine,
    ) -> Result<(), ErrorCode> {
        self.peer_of(user, serial)?.add_remote_candidate(line)
    }

    /// Début ou fin de parole (F25), diffusé à ceux qui voient le canal.
    /// Un utilisateur coupé par un admin ne parle pas (F108).
    pub(crate) fn speaking(
        &mut self,
        Participant { user, serial }: Participant,
        state: SpeakingState,
    ) -> Result<(), ErrorCode> {
        let channel = self.seat(user, serial)?;
        if self.mutes.contains(user) {
            return Err(ErrorCode::InvalidState);
        }
        let changed = ServerMessage::SpeakingChanged {
            user_id: user,
            channel_id: channel,
            state,
        };
        self.notices.push(Notice::Channel(channel, changed));
        Ok(())
    }

    /// Session d'un membre du vocal ; `invalid_state` hors du vocal ou
    /// avant l'offre initiale.
    fn peer_of(&mut self, user: UserId, serial: u64) -> Result<&mut Peer, ErrorCode> {
        self.seat(user, serial)?;
        self.peers.get_mut(&user).ok_or(ErrorCode::InvalidState)
    }

    /// Canal de la session `serial` de `user` ; `invalid_state` hors du
    /// vocal ou depuis une autre session.
    fn seat(&self, user: UserId, serial: u64) -> Result<ChannelId, ErrorCode> {
        self.presence
            .channel_of_session(user, serial)
            .ok_or(ErrorCode::InvalidState)
    }

    /// Envoie au client une offre pour les pistes à ajouter ou retirer,
    /// précédée d'un `voice_track` par piste ajoutée.
    fn renegotiate(&mut self, user: UserId) {
        let Some(renegotiation) = self.peers.get_mut(&user).and_then(Peer::renegotiate) else {
            return;
        };
        for (source, mid) in renegotiation.added {
            let track = ServerMessage::VoiceTrack {
                user_id: source,
                mid,
            };
            self.notices.push(Notice::To(user, track));
        }
        let offer = ServerMessage::SdpOffer {
            session: MediaSession::Voice,
            sdp: renegotiation.sdp,
        };
        self.notices.push(Notice::To(user, offer));
    }

    /// Datagramme routé vers la session vocale d'un utilisateur : remis à
    /// sa session, puis les trames qu'il libère sont relayées aux autres
    /// membres du canal.
    pub(crate) fn receive(&mut self, socket: &UdpSocket, datagram: Datagram) {
        let user = datagram.user;
        let Some(peer) = self.peers.get_mut(&user) else {
            return;
        };
        let verified = peer
            .link()
            .receive(datagram.at, datagram.source, &datagram.data);
        if verified {
            // Intégrité du STUN vérifiée : l'adresse est routée à la session.
            self.route(RouteChange::Learn(datagram.source, voice_key(user)));
        }
        self.poll(socket, user);
        self.relay_queued(socket);
    }

    /// Fait avancer le temps des sessions arrivées à échéance.
    pub(crate) fn tick(&mut self, socket: &UdpSocket, now: Instant) {
        let due: Vec<UserId> = self
            .peers
            .iter()
            .filter(|(_, peer)| peer.deadline() <= now)
            .map(|(user, _)| *user)
            .collect();
        for user in due {
            if let Some(peer) = self.peers.get_mut(&user) {
                peer.link().timeout(now);
            }
            self.poll(socket, user);
        }
        self.relay_queued(socket);
        self.drop_dead_sessions();
    }

    /// Envoie ce que les sessions modifiées par la signalisation ont à
    /// envoyer, et recalcule leurs échéances.
    pub(crate) fn flush(&mut self, socket: &UdpSocket) {
        // Une session fermée envoie sa fin une fois, au mieux, puis
        // disparaît ; ses dernières trames ne sont pas relayées.
        for mut peer in self.closing.drain(..) {
            peer.poll(socket, &mut self.scratch);
            self.scratch.clear();
        }
        let users: Vec<UserId> = self.peers.keys().copied().collect();
        for user in users {
            self.poll(socket, user);
        }
        self.relay_queued(socket);
    }

    /// Prochaine échéance parmi les sessions.
    pub(crate) fn next_deadline(&self) -> Option<Instant> {
        self.peers.values().map(Peer::deadline).min()
    }

    fn poll(&mut self, socket: &UdpSocket, user: UserId) {
        let Some(peer) = self.peers.get_mut(&user) else {
            return;
        };
        peer.poll(socket, &mut self.scratch);
        self.queue
            .extend(self.scratch.drain(..).map(|frame| (user, frame)));
    }

    /// Relaie chaque trame reçue aux autres membres du canal de son
    /// locuteur, et seulement à eux.
    fn relay_queued(&mut self, socket: &UdpSocket) {
        let Self {
            presence,
            peers,
            queue,
            scratch,
            ..
        } = self;
        while let Some((source, frame)) = queue.pop_front() {
            for listener in presence.listeners_of(source) {
                if let Some(peer) = peers.get_mut(&listener) {
                    peer.relay(source, &frame);
                    peer.poll(socket, scratch);
                    queue.extend(scratch.drain(..).map(|frame| (listener, frame)));
                }
            }
        }
    }

    /// Une session morte (ICE perdu) est fermée ; l'utilisateur reste dans
    /// le canal et peut renvoyer une offre.
    fn drop_dead_sessions(&mut self) {
        let dead: Vec<UserId> = self
            .peers
            .iter()
            .filter(|(_, peer)| !peer.is_alive())
            .map(|(user, _)| *user)
            .collect();
        for user in dead {
            self.peers.remove(&user);
            self.route(RouteChange::Forget(voice_key(user)));
        }
    }
}

/// Clé de routage de la session vocale de `user`.
pub(super) fn voice_key(user: UserId) -> RouteKey {
    RouteKey {
        user,
        session: MediaSession::Voice,
    }
}
