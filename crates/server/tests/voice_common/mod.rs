//! Outils des tests vocaux : serveur à deux canaux vocaux et un canal
//! texte, attente de messages, participant qui émet des trames factices.

#![allow(dead_code)]

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use disvoice_client_core::{Connection, OutgoingFrame, ServerState, VoiceSession};
use disvoice_protocol::{
    ChannelId, ClientMessage, ErrorCode, SelfVoice, ServerMessage, UserId, VoiceLeaveReason,
};
use disvoice_server::RunningServer;
use tempfile::TempDir;

use crate::common::{Client, config, config_with_admin, start_server};

/// Délai maximal d'attente d'un message.
pub const WAIT: Duration = Duration::from_secs(10);

/// Taille des trames factices : 20 ms à 64 kbit/s.
pub const FRAME_BYTES: usize = 160;

/// Trames à recevoir d'un autre participant pour dire qu'on l'entend (une
/// demi-seconde).
pub const ENOUGH: usize = 25;

/// Durée maximale d'un échange audio.
pub const RUN_TIMEOUT: Duration = Duration::from_secs(30);

/// Canaux de test : « salon » (vocal), « autre » (vocal, 96 kbit/s) et
/// « texte ».
const CHANNELS: &str = "[[channels]]\nname = \"salon\"\ntype = \"voice\"\n\
                        [[channels]]\nname = \"autre\"\ntype = \"voice\"\nbitrate_kbps = 96\n\
                        [[channels]]\nname = \"texte\"\ntype = \"text\"\n";

/// `join_voice` vers ce canal, micro et casque ouverts.
pub fn join(channel_id: ChannelId) -> ClientMessage {
    ClientMessage::JoinVoice {
        channel_id,
        self_voice: SelfVoice::Open,
    }
}

/// `voice_left` attendu (F136).
pub fn left(user_id: UserId, channel_id: ChannelId, reason: VoiceLeaveReason) -> ServerMessage {
    ServerMessage::VoiceLeft {
        user_id,
        channel_id,
        reason,
    }
}

/// Serveur de test et ses canaux.
pub struct VoiceServer {
    pub server: RunningServer,
    pub data: TempDir,
    pub lobby: ChannelId,
    pub other: ChannelId,
    pub text: ChannelId,
}

/// Démarre un serveur avec les canaux de test.
pub async fn start() -> VoiceServer {
    launch(config(CHANNELS)).await
}

/// Démarre un serveur avec les canaux de test et ces réglages (TOML).
pub async fn start_with_settings(settings: &str) -> VoiceServer {
    launch(config(&format!("{settings}\n{CHANNELS}"))).await
}

/// Démarre un serveur avec les canaux de test, où `admin` est admin.
pub async fn start_with_admin(admin: &Client) -> VoiceServer {
    launch(config_with_admin(admin, CHANNELS)).await
}

impl VoiceServer {
    /// Arrête le serveur puis le redémarre sur la même base (nouveaux
    /// ports) ; les canaux gardent leurs identifiants.
    pub async fn restart(self, admin: &Client) -> VoiceServer {
        let VoiceServer {
            server,
            data,
            lobby,
            other,
            text,
        } = self;
        server.shutdown().await;
        let server = start_server(config_with_admin(admin, CHANNELS), data.path()).await;
        VoiceServer {
            server,
            data,
            lobby,
            other,
            text,
        }
    }
}

async fn launch(config: disvoice_server::Config) -> VoiceServer {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config, data.path()).await;
    let probe = Client::new();
    let connection = probe
        .connect(server.local_addr(), "sonde", None)
        .await
        .unwrap();
    let id = |name: &str| {
        connection
            .welcome()
            .server
            .channels
            .iter()
            .find(|channel| channel.name.as_str() == name)
            .unwrap()
            .id
    };
    let (lobby, other, text) = (id("salon"), id("autre"), id("texte"));
    connection.close().await.unwrap();
    VoiceServer {
        server,
        data,
        lobby,
        other,
        text,
    }
}

/// Client connecté, avec son identité gardée en vie.
pub struct Member {
    pub client: Client,
    pub connection: Connection,
    pub user_id: UserId,
}

impl Member {
    /// Connecte un nouveau client.
    pub async fn connect(server: &VoiceServer, nickname: &str) -> Self {
        Self::connect_as(server, Client::new(), nickname).await
    }

    /// Connecte un client existant (un admin, par exemple).
    pub async fn connect_as(server: &VoiceServer, client: Client, nickname: &str) -> Self {
        let connection = client
            .connect(server.server.local_addr(), nickname, None)
            .await
            .unwrap();
        let user_id = connection.welcome().user_id;
        Self {
            client,
            connection,
            user_id,
        }
    }

    /// Attend un message qui satisfait `wanted` ; les autres sont ignorés.
    pub async fn expect(&mut self, wanted: impl Fn(&ServerMessage) -> bool) -> ServerMessage {
        tokio::time::timeout(WAIT, async {
            loop {
                let message = self.connection.next_message().await.unwrap();
                if wanted(&message) {
                    return message;
                }
            }
        })
        .await
        .expect("message attendu non reçu")
    }

    /// Envoie une requête et attend sa réponse : `Ok` pour `ack`. Les
    /// messages reçus avant la réponse sont perdus.
    pub async fn request(&mut self, message: ClientMessage) -> Result<(), ErrorCode> {
        let id = self.connection.send(message).await.unwrap();
        match self
            .expect(|message| match message {
                ServerMessage::Ack { request_id } => *request_id == id,
                ServerMessage::Error { request_id, .. } => *request_id == Some(id),
                _ => false,
            })
            .await
        {
            ServerMessage::Error { error, .. } => Err(error),
            _ => Ok(()),
        }
    }
}

/// Charge utile factice vérifiable : identifiant de l'émetteur, numéro de
/// trame, puis bourrage jusqu'à une taille réaliste.
pub fn synthetic_payload(sender: UserId, sequence: u64) -> Vec<u8> {
    let mut payload = Vec::with_capacity(FRAME_BYTES);
    payload.extend_from_slice(&sender.get().to_be_bytes());
    payload.extend_from_slice(&sequence.to_be_bytes());
    payload.resize(FRAME_BYTES, 0xA5);
    payload
}

/// Émetteur déclaré dans une charge utile factice.
pub fn payload_sender(payload: &[u8]) -> Option<u64> {
    let bytes: [u8; 8] = payload.get(..8)?.try_into().ok()?;
    Some(u64::from_be_bytes(bytes))
}

/// Participant au vocal : envoie une trame toutes les 20 ms et compte ce
/// qu'il reçoit, par locuteur.
pub struct Speaker {
    pub member: Member,
    pub session: VoiceSession,
    pub state: ServerState,
    pub received: HashMap<UserId, usize>,
    sequence: u64,
}

impl Speaker {
    /// Connecte un client et le fait entrer dans `channel`.
    pub async fn join(server: &VoiceServer, nickname: &str, channel: ChannelId) -> Self {
        Self::join_as(server, Client::new(), nickname, channel).await
    }

    /// Connecte ce client (un admin, une identité qui revient) et le fait
    /// entrer dans `channel`.
    pub async fn join_as(
        server: &VoiceServer,
        client: Client,
        nickname: &str,
        channel: ChannelId,
    ) -> Self {
        let mut member = Member::connect_as(server, client, nickname).await;
        let state = ServerState::from_welcome(member.connection.welcome());
        let session = VoiceSession::join(&mut member.connection, channel)
            .await
            .unwrap();
        Self {
            member,
            session,
            state,
            received: HashMap::new(),
            sequence: 0,
        }
    }

    /// Quitte le canal ; le serveur ferme sa session WebRTC.
    pub async fn leave(&mut self) {
        self.member
            .request(ClientMessage::LeaveVoice)
            .await
            .unwrap();
    }

    /// Fait vivre la session jusqu'à ce qu'elle soit établie (ICE et DTLS),
    /// pour que des requêtes ultérieures ne perdent pas sa signalisation.
    pub async fn settle(&mut self) {
        let state = self.session.connection_state();
        self.run_until(RUN_TIMEOUT, |_| *state.borrow()).await;
        assert!(*state.borrow(), "session vocale non établie");
    }

    /// Après `voice_moved` (F110) : rouvre une session WebRTC dans le
    /// nouveau canal, par une offre seule, sans `join_voice`.
    pub async fn reopen(&mut self) {
        let local_ip = self.member.connection.local_addr().unwrap().ip();
        let (session, offer) = VoiceSession::start(local_ip).await.unwrap();
        self.member.connection.send(offer).await.unwrap();
        std::mem::replace(&mut self.session, session).close().await;
    }

    /// Rejoint `channel` avec une nouvelle session WebRTC.
    pub async fn rejoin(&mut self, channel: ChannelId) {
        let session = VoiceSession::join(&mut self.member.connection, channel)
            .await
            .unwrap();
        std::mem::replace(&mut self.session, session).close().await;
    }

    /// Fait vivre la session (signalisation, envoi, réception) jusqu'à ce
    /// que `done` soit vrai ou que le délai expire.
    pub async fn run_until(&mut self, timeout: Duration, done: impl Fn(&Self) -> bool) {
        let deadline = tokio::time::Instant::now() + timeout;
        let mut ticker = tokio::time::interval(Duration::from_millis(20));
        while !done(self) && tokio::time::Instant::now() < deadline {
            tokio::select! {
                _ = ticker.tick() => self.send_next(),
                message = self.member.connection.next_message() => {
                    let message = message.unwrap();
                    self.state.apply(&message);
                    if let Some(reply) = self.session.handle_server_message(&message).await.unwrap() {
                        self.member.connection.send(reply).await.unwrap();
                    }
                }
                frame = self.session.next_frame() => {
                    let frame = frame.expect("session vocale fermée");
                    assert_eq!(
                        payload_sender(&frame.payload),
                        Some(frame.user_id.get()),
                        "trame attribuée au mauvais locuteur"
                    );
                    assert_eq!(frame.payload.len(), FRAME_BYTES);
                    *self.received.entry(frame.user_id).or_default() += 1;
                }
                () = tokio::time::sleep_until(deadline) => {}
            }
        }
    }

    /// Attend la fin de la session WebRTC côté client (fermée par le
    /// serveur) en jetant les trames encore en route ; `false` si elle
    /// est toujours ouverte après `timeout`.
    pub async fn wait_closed(&mut self, timeout: Duration) -> bool {
        tokio::time::timeout(timeout, async {
            while self.session.next_frame().await.is_some() {}
        })
        .await
        .is_ok()
    }

    fn send_next(&mut self) {
        let payload = synthetic_payload(self.member.user_id, self.sequence);
        let frame = OutgoingFrame {
            sequence: self.sequence,
            payload,
        };
        self.sequence += 1;
        // File pleine : trame perdue, comme en direct.
        let _ = self.session.send_frame(frame);
    }
}

/// Alice parle avec bob jusqu'à l'avoir assez entendu.
pub async fn converse(alice: &mut Speaker, bob: &mut Speaker) {
    let bob_id = bob.member.user_id;
    let heard = AtomicBool::new(false);
    tokio::join!(
        alice.run_until(RUN_TIMEOUT, |speaker| {
            let enough = speaker.received.get(&bob_id).copied().unwrap_or(0) >= ENOUGH;
            heard.store(enough, Ordering::SeqCst);
            enough
        }),
        bob.run_until(RUN_TIMEOUT, |_| heard.load(Ordering::SeqCst)),
    );
    assert!(
        heard.load(Ordering::SeqCst),
        "alice n'entend pas bob : {:?}",
        alice.received
    );
}
