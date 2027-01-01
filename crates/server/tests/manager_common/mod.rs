//! Tools for the multi-server manager tests: a manager in a
//! temporary folder, with short reconnection waits, and waits
//! driven by its events.

#![allow(dead_code)]

use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use disvoice_client_core::{
    ConnectRequest, Identity, Jitter, Keepalive, KnownServers, ManagerOptions, OutgoingFrame,
    ReconnectPolicy, ServerEvent, ServerId, ServerManager, VoiceFrame, VoiceIo,
};
use disvoice_protocol::{ChannelId, Nickname, UserId};
use disvoice_server::Config;
use tempfile::TempDir;
use tokio::net::UdpSocket;
use tokio::task::JoinHandle;

use crate::common::address;
use crate::common::settings::OPEN_DEFAULTS;
use crate::voice_common::{ENOUGH, RUN_TIMEOUT, Speaker, synthetic_payload};

/// Maximum wait time (reconnections included).
pub const WAIT: Duration = Duration::from_secs(30);

/// Fixed jitter: reproducible waits.
pub struct FixedJitter(pub f64);

impl Jitter for FixedJitter {
    fn sample(&self) -> f64 {
        self.0
    }
}

/// Test manager and its voice channels.
pub struct Managed {
    pub manager: ServerManager,
    pub io: VoiceIo,
    pub dir: TempDir,
    pub identity: Arc<Identity>,
    /// Events received, in order.
    pub events: Vec<ServerEvent>,
}

impl Managed {
    /// New manager: new identity, waits of 100 ms to 1 s.
    pub fn new() -> Self {
        let dir = tempfile::tempdir().expect("temporary folder");
        let (identity, _) = Identity::load_or_create(dir.path()).expect("identity");
        let identity = Arc::new(identity);
        let known = KnownServers::load(dir.path()).expect("known servers");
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

    /// Adds a local server.
    pub fn add(&mut self, server: SocketAddr, nickname: &str) -> ServerId {
        let request = ConnectRequest {
            address: address(server),
            nickname: Nickname::new(nickname).expect("valid nickname"),
            password: None,
        };
        self.manager.add_server(request).expect("new server")
    }

    /// Reads the events until `done` is true.
    pub async fn wait(&mut self, what: &str, done: impl Fn(&Self) -> bool) {
        let waiting = async {
            while !done(self) {
                let event = self.manager.next_event().await.expect("event");
                self.events.push(event);
            }
        };
        tokio::time::timeout(WAIT, waiting)
            .await
            .unwrap_or_else(|_| panic!("expected: {what}; events: {:#?}", self.events));
    }

    /// Does the last event received from `server` satisfy `wanted`?
    pub fn saw(&self, server: ServerId, wanted: impl Fn(&ServerEvent) -> bool) -> bool {
        self.events
            .iter()
            .any(|event| event.server == server && wanted(event))
    }

    /// Identifier of the user on a connected server.
    pub fn me(&self, server: ServerId) -> UserId {
        self.manager
            .state(server)
            .expect("server synchronized")
            .user_id()
    }

    /// The manager (on `server`) and `speaker` hear each other.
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
                        let frame = frame.expect("voice frames");
                        let of_other = matches!(
                            &frame.frame,
                            VoiceFrame::Member(frame) if frame.user_id == other
                        );
                        if frame.server == server && of_other {
                            received += 1;
                            heard.store(received >= ENOUGH, Ordering::SeqCst);
                        }
                    }
                    event = self.manager.next_event() => {
                        self.events.push(event.expect("event"));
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
        assert!(received >= ENOUGH, "the manager does not hear {other}");
        let counts = &speaker.received;
        assert!(
            counts.get(&me).copied().unwrap_or(0) >= ENOUGH,
            "{other} does not hear the manager: {counts:?}"
        );
    }
}

/// Two free ports on loopback: TCP for the WebSocket, UDP for
/// audio. They are released right away, for a server restarted
/// afterwards on the same ports.
pub fn free_ports() -> (u16, u16) {
    let tcp = std::net::TcpListener::bind("127.0.0.1:0").expect("free TCP port");
    let udp = std::net::UdpSocket::bind("127.0.0.1:0").expect("free UDP port");
    (
        tcp.local_addr().expect("TCP address").port(),
        udp.local_addr().expect("UDP address").port(),
    )
}

/// Channels of the voice tests: "salon" and "autre" (voice), "texte".
const CHANNELS: &str = "[[channels]]\nname = \"salon\"\ntype = \"voice\"\n\
                        [[channels]]\nname = \"autre\"\ntype = \"voice\"\n\
                        [[channels]]\nname = \"texte\"\ntype = \"text\"\n";

/// Configuration on fixed ports (to restart at the same place),
/// with the voice test channels and an optional public audio address
/// (IP or name, with or without port). `extra` is added before the
/// channels.
pub fn config_on(ports: (u16, u16), public: Option<&str>, extra: &str) -> Config {
    let public = public
        .map(|address| format!("public_audio_address = \"{address}\"\n"))
        .unwrap_or_default();
    let text = format!(
        "name = \"Serveur de test\"\nmax_users = 50\n{extra}\n{OPEN_DEFAULTS}{CHANNELS}\
         [network]\nbind_address = \"127.0.0.1\"\nwebsocket_port = {}\naudio_port = {}\n{public}",
        ports.0, ports.1
    );
    Config::from_toml(&text).expect("valid test configuration")
}

/// Identifier of a channel from its name, in the state of a server.
pub fn channel_named(managed: &Managed, server: ServerId, name: &str) -> ChannelId {
    managed
        .manager
        .state(server)
        .expect("server synchronized")
        .channels()
        .iter()
        .find(|channel| channel.name.as_str() == name)
        .expect("known channel")
        .id
}

/// UDP relay between the clients and the audio port of the server, which can be
/// cut: simulates the loss of the audio path (ICE) while the WebSocket
/// stays open. The server announces it as public address.
pub struct UdpRelay {
    pub address: SocketAddr,
    blocked: Arc<AtomicBool>,
    task: JoinHandle<()>,
}

impl UdpRelay {
    /// Starts a relay to `upstream`.
    pub async fn start(upstream: SocketAddr) -> Self {
        let front = UdpSocket::bind("127.0.0.1:0").await.expect("relay port");
        let front = Arc::new(front);
        let address = front.local_addr().expect("relay address");
        let blocked = Arc::new(AtomicBool::new(false));
        let task = tokio::spawn(relay(front, upstream, Arc::clone(&blocked)));
        Self {
            address,
            blocked,
            task,
        }
    }

    /// Cuts (`true`) or restores the passing of datagrams.
    pub fn cut(&self, blocked: bool) {
        self.blocked.store(blocked, Ordering::SeqCst);
    }
}

impl Drop for UdpRelay {
    fn drop(&mut self) {
        self.task.abort();
    }
}

/// One upstream port per client, so that the server distinguishes the clients.
async fn relay(front: Arc<UdpSocket>, upstream: SocketAddr, blocked: Arc<AtomicBool>) {
    let mut backs: HashMap<SocketAddr, Arc<UdpSocket>> = HashMap::new();
    // The return tasks stop with the relay.
    let mut returns = tokio::task::JoinSet::new();
    let mut buffer = vec![0u8; 2048];
    while let Ok((length, client)) = front.recv_from(&mut buffer).await {
        if blocked.load(Ordering::SeqCst) {
            continue;
        }
        let back = match backs.get(&client) {
            Some(back) => Arc::clone(back),
            None => {
                let back = Arc::new(UdpSocket::bind("127.0.0.1:0").await.expect("upstream port"));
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
