//! État du relais vocal : présence, sessions WebRTC et routage des trames.
//! Toutes les méthodes sont synchrones ; les messages à envoyer sur le
//! WebSocket sont accumulés dans `notices`, que la boucle de la tâche
//! transmet ensuite au registre des sessions.

use std::collections::{HashMap, VecDeque};
use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::time::Instant;

use disvoice_protocol::{
    ChannelId, ErrorCode, IceCandidateLine, ServerMessage, SessionDescription, SpeakingState,
    UserId, VoiceState,
};
use str0m::Input;
use str0m::config::CryptoProvider;
use str0m::media::MediaData;
use tokio::net::UdpSocket;

use super::demux::Demux;
use super::peer::{Peer, PeerSetup};
use super::presence::{Participant, Presence};

/// Message de signalisation à envoyer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Notice {
    /// Aux connectés qui voient ce canal (F12, F25, F74).
    Channel(ChannelId, ServerMessage),
    /// À un seul utilisateur.
    To(UserId, ServerMessage),
}

/// Relais vocal : un seul propriétaire, la tâche du vocal.
pub(crate) struct Relay {
    crypto: Arc<CryptoProvider>,
    /// Port UDP local, annoncé dans les candidats.
    audio_port: u16,
    /// Adresse d'écoute ; si elle n'est pas « toutes les interfaces », c'est
    /// elle qui est annoncée.
    bind_ip: IpAddr,
    /// Adresse publique configurée (NAT, Docker) : annoncée en priorité.
    announced: Option<SocketAddr>,
    presence: Presence,
    peers: HashMap<UserId, Peer>,
    demux: Demux<UserId>,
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
    /// Relais vide.
    pub(crate) fn new(
        crypto: Arc<CryptoProvider>,
        local: SocketAddr,
        announced: Option<SocketAddr>,
    ) -> Self {
        Self {
            crypto,
            audio_port: local.port(),
            bind_ip: local.ip(),
            announced,
            presence: Presence::default(),
            peers: HashMap::new(),
            demux: Demux::default(),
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

    /// Présences, pour `welcome`.
    pub(crate) fn states(&self) -> Vec<VoiceState> {
        self.presence.states()
    }

    /// `user` rejoint `channel` ; il quitte d'abord son canal précédent.
    pub(crate) fn join(&mut self, Participant { user, serial }: Participant, channel: ChannelId) {
        if let Some(previous) = self.presence.join(user, serial, channel) {
            self.depart(user, previous);
        }
        let listeners: Vec<UserId> = self.presence.listeners_of(user).collect();
        for listener in listeners {
            if let Some(peer) = self.peers.get_mut(&listener) {
                peer.tracks_mut().open(user);
            }
            self.renegotiate(listener);
        }
        let joined = ServerMessage::VoiceJoined {
            user_id: user,
            channel_id: channel,
        };
        self.notices.push(Notice::Channel(channel, joined));
    }

    /// `user` quitte le vocal (requête, expulsion…).
    pub(crate) fn leave(&mut self, user: UserId) {
        if let Some(channel) = self.presence.leave(user, None) {
            self.depart(user, channel);
        }
    }

    /// Fin de la session `serial` : `user` quitte le vocal seulement si sa
    /// place appartient à cette session (une session remplacée ne fait pas
    /// sortir la nouvelle).
    pub(crate) fn disconnect(&mut self, Participant { user, serial }: Participant) {
        if let Some(channel) = self.presence.leave(user, Some(serial)) {
            self.depart(user, channel);
        }
    }

    /// Libère ces places (canal supprimé ou devenu invisible pour son
    /// occupant) ; une place déjà quittée ou changée est ignorée.
    pub(crate) fn evict(&mut self, seats: &[VoiceState]) {
        for seat in seats {
            if self.presence.channel_of(seat.user_id) == Some(seat.channel_id) {
                self.leave(seat.user_id);
            }
        }
    }

    /// Ferme la session de `user`, retire sa voix des autres membres de
    /// `channel` et annonce son départ. Sa place est déjà libérée.
    fn depart(&mut self, user: UserId, channel: ChannelId) {
        if let Some(mut peer) = self.peers.remove(&user) {
            peer.close();
            self.demux.forget(user);
            self.closing.push(peer);
        }
        for member in self.presence.members(channel) {
            if let Some(peer) = self.peers.get_mut(&member) {
                peer.tracks_mut().stop(user);
            }
            self.renegotiate(member);
        }
        let left = ServerMessage::VoiceLeft {
            user_id: user,
            channel_id: channel,
        };
        self.notices.push(Notice::Channel(channel, left));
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
            Some(peer) => peer.accept_offer(sdp.as_str())?,
            None => self.open_peer(user, local_ip, sdp, now)?,
        };
        self.notices
            .push(Notice::To(user, ServerMessage::SdpAnswer { sdp: answer }));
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
        let setup = PeerSetup {
            crypto: Arc::clone(&self.crypto),
            candidate: self.candidate_for(local_ip),
        };
        let (mut peer, answer) = Peer::open(&setup, sdp.as_str(), now)?;
        for source in self.presence.listeners_of(user) {
            peer.tracks_mut().open(source);
        }
        self.peers.insert(user, peer);
        Ok(answer)
    }

    /// Candidat annoncé à un client qui joint le serveur par `local_ip` :
    /// l'adresse publique configurée, sinon l'adresse d'écoute, sinon (écoute
    /// sur toutes les interfaces) celle par laquelle il nous a joints.
    pub(super) fn candidate_for(&self, local_ip: IpAddr) -> SocketAddr {
        if let Some(announced) = self.announced {
            return announced;
        }
        let ip = if self.bind_ip.is_unspecified() {
            local_ip
        } else {
            self.bind_ip
        };
        SocketAddr::new(ip, self.audio_port)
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
    pub(crate) fn speaking(
        &mut self,
        Participant { user, serial }: Participant,
        state: SpeakingState,
    ) -> Result<(), ErrorCode> {
        let channel = self.seat(user, serial)?;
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
            sdp: renegotiation.sdp,
        };
        self.notices.push(Notice::To(user, offer));
    }

    /// Datagramme reçu sur le port audio : remis à sa session, puis les
    /// trames qu'il libère sont relayées aux autres membres du canal.
    pub(crate) fn receive(&mut self, socket: &UdpSocket, input: Input) {
        let Input::Receive(_, receive) = &input else {
            return;
        };
        let peers = &self.peers;
        let routed = self
            .demux
            .route(receive.source, peers.keys().copied(), |user| {
                peers.get(&user).is_some_and(|peer| peer.accepts(&input))
            });
        let Some(user) = routed else {
            return;
        };
        if let Some(peer) = self.peers.get_mut(&user) {
            peer.handle(input);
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
                peer.handle(Input::Timeout(now));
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
            self.demux.forget(user);
        }
    }
}
