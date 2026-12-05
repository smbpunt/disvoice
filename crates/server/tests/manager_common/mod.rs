//! Outils des tests du gestionnaire multi-serveurs : un gestionnaire dans un
//! dossier temporaire, avec des attentes de reconnexion courtes, et des
//! attentes pilotées par ses événements.

#![allow(dead_code)]

use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use disvoice_client_core::{
    ConnectRequest, Identity, Jitter, Keepalive, KnownServers, ManagerOptions, OutgoingFrame,
    ReconnectPolicy, ServerEvent, ServerId, ServerManager, VoiceIo,
};
use disvoice_protocol::{ChannelId, Nickname, UserId};
use disvoice_server::Config;
use tempfile::TempDir;
use tokio::net::UdpSocket;
use tokio::task::JoinHandle;

use crate::common::address;
use crate::voice_common::{ENOUGH, RUN_TIMEOUT, Speaker, synthetic_payload};

/// Délai maximal d'une attente (reconnexions comprises).
pub const WAIT: Duration = Duration::from_secs(30);

/// Gigue fixe : attentes reproductibles.
pub struct FixedJitter(pub f64);

impl Jitter for FixedJitter {
    fn sample(&self) -> f64 {
        self.0
    }
}

/// Gestionnaire de test et ses canaux vocaux.
pub struct Managed {
    pub manager: ServerManager,
    pub io: VoiceIo,
    pub dir: TempDir,
    pub identity: Arc<Identity>,
    /// Événements reçus, dans l'ordre.
    pub events: Vec<ServerEvent>,
}

impl Managed {
    /// Gestionnaire neuf : nouvelle identité, attentes de 100 ms à 1 s.
    pub fn new() -> Self {
        let dir = tempfile::tempdir().expect("dossier temporaire");
        let (identity, _) = Identity::load_or_create(dir.path()).expect("identité");
        let identity = Arc::new(identity);
        let known = KnownServers::load(dir.path()).expect("serveurs connus");
        let options = ManagerOptions {
            reconnect: ReconnectPolicy {
                initial: Duration::from_millis(100),
                max: Duration::from_secs(1),
            },
            keepalive: Keepalive::default(),
            jitter: Arc::new(FixedJitter(0.5)),
        };
        let (manager, io) = ServerManager::new(Arc::clone(&identity), known, options);
        Self {
            manager,
            io,
            dir,
            identity,
            events: Vec::new(),
        }
    }

    /// Ajoute un serveur local.
    pub fn add(&mut self, server: SocketAddr, nickname: &str) -> ServerId {
        let request = ConnectRequest {
            address: address(server),
            nickname: Nickname::new(nickname).expect("pseudo valide"),
            password: None,
        };
        self.manager.add_server(request).expect("serveur nouveau")
    }

    /// Lit les événements jusqu'à ce que `done` soit vrai.
    pub async fn wait(&mut self, what: &str, done: impl Fn(&Self) -> bool) {
        let waiting = async {
            while !done(self) {
                let event = self.manager.next_event().await.expect("événement");
                self.events.push(event);
            }
        };
        tokio::time::timeout(WAIT, waiting)
            .await
            .unwrap_or_else(|_| panic!("attendu : {what} ; événements : {:#?}", self.events));
    }

    /// Le dernier événement reçu de `server` vérifie-t-il `wanted` ?
    pub fn saw(&self, server: ServerId, wanted: impl Fn(&ServerEvent) -> bool) -> bool {
        self.events
            .iter()
            .any(|event| event.server == server && wanted(event))
    }

    /// Identifiant de l'utilisateur sur un serveur connecté.
    pub fn me(&self, server: ServerId) -> UserId {
        self.manager
            .state(server)
            .expect("serveur synchronisé")
            .user_id()
    }

    /// Le gestionnaire (sur `server`) et `speaker` s'entendent mutuellement.
    pub async fn converse(&mut self, server: ServerId, speaker: &mut Speaker) {
        let me = self.me(server);
        let other = speaker.member.user_id;
        let heard = AtomicBool::new(false);
        let spoken = AtomicBool::new(false);
        let managed = async {
            let mut received = 0usize;
            let mut sequence = 0u64;
            let mut ticker = tokio::time::interval(Duration::from_millis(20));
            let deadline = tokio::time::Instant::now() + RUN_TIMEOUT;
            let done = |received| received >= ENOUGH && spoken.load(Ordering::SeqCst);
            while !done(received) && tokio::time::Instant::now() < deadline {
                tokio::select! {
                    _ = ticker.tick() => {
                        let payload = synthetic_payload(me, sequence);
                        self.io.outgoing.send(OutgoingFrame { sequence, payload });
                        sequence += 1;
                    }
                    frame = self.io.incoming.recv() => {
                        let frame = frame.expect("trames vocales");
                        if frame.server == server && frame.frame.user_id == other {
                            received += 1;
                            heard.store(received >= ENOUGH, Ordering::SeqCst);
                        }
                    }
                    event = self.manager.next_event() => {
                        self.events.push(event.expect("événement"));
                    }
                }
            }
            received
        };
        let (received, ()) = tokio::join!(
            managed,
            speaker.run_until(RUN_TIMEOUT, |speaker| {
                let enough = speaker.received.get(&me).copied().unwrap_or(0) >= ENOUGH;
                spoken.store(enough, Ordering::SeqCst);
                enough && heard.load(Ordering::SeqCst)
            }),
        );
        assert!(received >= ENOUGH, "le gestionnaire n'entend pas {other}");
        let counts = &speaker.received;
        assert!(
            counts.get(&me).copied().unwrap_or(0) >= ENOUGH,
            "{other} n'entend pas le gestionnaire : {counts:?}"
        );
    }
}

/// Deux ports libres sur la boucle locale : TCP pour le WebSocket, UDP pour
/// l'audio. Ils sont relâchés aussitôt, pour un serveur qu'on redémarre
/// ensuite sur les mêmes ports.
pub fn free_ports() -> (u16, u16) {
    let tcp = std::net::TcpListener::bind("127.0.0.1:0").expect("port TCP libre");
    let udp = std::net::UdpSocket::bind("127.0.0.1:0").expect("port UDP libre");
    (
        tcp.local_addr().expect("adresse TCP").port(),
        udp.local_addr().expect("adresse UDP").port(),
    )
}

/// Canaux des tests vocaux : « salon » et « autre » (vocaux), « texte ».
const CHANNELS: &str = "[[channels]]\nname = \"salon\"\ntype = \"voice\"\n\
                        [[channels]]\nname = \"autre\"\ntype = \"voice\"\n\
                        [[channels]]\nname = \"texte\"\ntype = \"text\"\n";

/// Configuration sur des ports fixes (pour redémarrer au même endroit),
/// avec les canaux des tests vocaux et une adresse audio publique
/// éventuelle (IP ou nom, avec ou sans port). `extra` est ajouté avant les
/// canaux.
pub fn config_on(ports: (u16, u16), public: Option<&str>, extra: &str) -> Config {
    let public = public
        .map(|address| format!("public_audio_address = \"{address}\"\n"))
        .unwrap_or_default();
    let text = format!(
        "name = \"Serveur de test\"\nmax_users = 50\ndefault_bitrate_kbps = 64\n{extra}\n{CHANNELS}\
         [network]\nbind_address = \"127.0.0.1\"\nwebsocket_port = {}\naudio_port = {}\n{public}",
        ports.0, ports.1
    );
    Config::from_toml(&text).expect("configuration de test valide")
}

/// Identifiant d'un canal d'après son nom, dans l'état d'un serveur.
pub fn channel_named(managed: &Managed, server: ServerId, name: &str) -> ChannelId {
    managed
        .manager
        .state(server)
        .expect("serveur synchronisé")
        .channels()
        .iter()
        .find(|channel| channel.name.as_str() == name)
        .expect("canal connu")
        .id
}

/// Relais UDP entre les clients et le port audio du serveur, qu'on peut
/// couper : simule la perte du chemin audio (ICE) alors que le WebSocket
/// reste ouvert. Le serveur l'annonce comme adresse publique.
pub struct UdpRelay {
    pub address: SocketAddr,
    blocked: Arc<AtomicBool>,
    task: JoinHandle<()>,
}

impl UdpRelay {
    /// Démarre un relais vers `upstream`.
    pub async fn start(upstream: SocketAddr) -> Self {
        let front = UdpSocket::bind("127.0.0.1:0")
            .await
            .expect("port du relais");
        let front = Arc::new(front);
        let address = front.local_addr().expect("adresse du relais");
        let blocked = Arc::new(AtomicBool::new(false));
        let task = tokio::spawn(relay(front, upstream, Arc::clone(&blocked)));
        Self {
            address,
            blocked,
            task,
        }
    }

    /// Coupe (`true`) ou rétablit le passage des datagrammes.
    pub fn cut(&self, blocked: bool) {
        self.blocked.store(blocked, Ordering::SeqCst);
    }
}

impl Drop for UdpRelay {
    fn drop(&mut self) {
        self.task.abort();
    }
}

/// Un port amont par client, pour que le serveur distingue les clients.
async fn relay(front: Arc<UdpSocket>, upstream: SocketAddr, blocked: Arc<AtomicBool>) {
    let mut backs: HashMap<SocketAddr, Arc<UdpSocket>> = HashMap::new();
    // Les tâches de retour s'arrêtent avec le relais.
    let mut returns = tokio::task::JoinSet::new();
    let mut buffer = vec![0u8; 2048];
    while let Ok((length, client)) = front.recv_from(&mut buffer).await {
        if blocked.load(Ordering::SeqCst) {
            continue;
        }
        let back = match backs.get(&client) {
            Some(back) => Arc::clone(back),
            None => {
                let back = Arc::new(UdpSocket::bind("127.0.0.1:0").await.expect("port amont"));
                returns.spawn(back_to_client(
                    Arc::clone(&back),
                    Arc::clone(&front),
                    client,
                    Arc::clone(&blocked),
                ));
                backs.insert(client, Arc::clone(&back));
                back
            }
        };
        let _ = back.send_to(&buffer[..length], upstream).await;
    }
}

async fn back_to_client(
    back: Arc<UdpSocket>,
    front: Arc<UdpSocket>,
    client: SocketAddr,
    blocked: Arc<AtomicBool>,
) {
    let mut buffer = vec![0u8; 2048];
    while let Ok((length, _)) = back.recv_from(&mut buffer).await {
        if !blocked.load(Ordering::SeqCst) {
            let _ = front.send_to(&buffer[..length], client).await;
        }
    }
}
