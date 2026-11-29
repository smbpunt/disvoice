//! Prototype T19 (jetable, branche de prototype) : relais vocal et relais
//! d'écran sur un seul port UDP, chacun dans sa tâche Tokio.
//!
//! - Une seule boucle de réception UDP. Elle route chaque datagramme par
//!   (utilisateur, session) : le premier paquet STUN d'une adresse porte
//!   l'`ufrag` du serveur (attribut USERNAME), ce qui désigne la session ;
//!   l'adresse est ensuite mémorisée pour DTLS, SRTP et SRTCP.
//! - Tâche « voix » : copie réduite du relais vocal du serveur (un `Rtc`
//!   str0m par participant, Opus seulement, une piste par autre membre).
//!   Pour le prototype, le client propose ses pistes de réception au lieu
//!   d'attendre une renégociation du serveur ; le chemin des trames est le
//!   même (écriture d'une `Arc<[u8]>` partagée, puis `poll`).
//! - Tâche « écran » : session `screen`, H.264 (un seul type de charge et
//!   son RTX) et Opus ; le partageur envoie, le spectateur propose une piste
//!   vidéo et une piste audio en réception, dont le serveur change la
//!   source sans renégocier. Demande d'image clé à l'arrivée d'un
//!   spectateur, au plus une toutes les 500 ms par partage.
//!
//! Signalisation propre au prototype : JSON ligne par ligne sur TCP.
//!
//! ```text
//! cargo run --release -p disvoice-server --example screen_relay -- \
//!     --signal 127.0.0.1:47000 --udp 127.0.0.1:47001
//! ```

use std::collections::{HashMap, VecDeque};
use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use clap::Parser;
use serde_json::{Value, json};
use str0m::config::CryptoProvider;
use str0m::media::{Direction, KeyframeRequestKind, MediaData, MediaKind, Mid, Pt};
use str0m::net::{Protocol, Receive};
use str0m::{Candidate, Event, IceConnectionState, Input, Output, Rtc, RtcConfig};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream, UdpSocket};
use tokio::sync::{mpsc, oneshot};

/// Taille du tampon de réception UDP.
const DATAGRAM_BUFFER: usize = 2048;
/// File de datagrammes vers chaque tâche ; au-delà, le datagramme est perdu
/// (et compté) plutôt que de bloquer la boucle de réception.
const DATAGRAM_QUEUE: usize = 4096;
/// Intervalle minimal entre deux demandes d'image clé d'un même partage.
const KEYFRAME_INTERVAL: Duration = Duration::from_millis(500);
/// Taille maximale d'une trame Opus (RFC 6716).
const MAX_OPUS_BYTES: usize = 1275;
/// Attente maximale sans échéance.
const IDLE_WAKEUP: Duration = Duration::from_secs(1);
/// Type de charge H.264 et son RTX : un seul profil dans l'offre.
const H264_PT: u8 = 108;
const H264_RTX_PT: u8 = 109;
/// Constrained Baseline 3.1 : sans images B.
const H264_PROFILE: u32 = 0x42e01f;

#[derive(Debug, Parser)]
struct Args {
    /// Adresse d'écoute de la signalisation (TCP).
    #[arg(long, default_value = "127.0.0.1:47000")]
    signal: SocketAddr,
    /// Port UDP unique, voix et écran.
    #[arg(long, default_value = "127.0.0.1:47001")]
    udp: SocketAddr,
    /// Tampon de renvoi vidéo de str0m (paquets par piste vidéo sortante).
    #[arg(long, default_value_t = 1000)]
    send_buffer_video: usize,
    /// Fenêtre de réordonnancement vidéo de str0m à la réception des
    /// partages (paquets ; défaut de str0m : 30).
    #[arg(long, default_value_t = 30)]
    reorder_video: usize,
    /// Plafond de spectateurs par partage (repli), aucun par défaut.
    #[arg(long)]
    max_viewers: Option<usize>,
}

type User = u64;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Session {
    Voice,
    Screen,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct Key {
    user: User,
    session: Session,
}

/// Datagramme routé vers une tâche.
struct Datagram {
    user: User,
    at: Instant,
    source: SocketAddr,
    data: Vec<u8>,
}

/// Mise à jour de la table de routage de la boucle de réception.
enum Route {
    Register(String, Key),
    Forget(Key),
}

/// Compteurs de la boucle de réception.
#[derive(Default)]
struct RecvCounters {
    voice: AtomicU64,
    screen: AtomicU64,
    voice_dropped: AtomicU64,
    screen_dropped: AtomicU64,
    unrouted: AtomicU64,
}

type Reply = oneshot::Sender<Result<Value, String>>;

enum VoiceCommand {
    Join {
        user: User,
        channel: u32,
    },
    Offer {
        user: User,
        sdp: String,
        reply: Reply,
    },
    Leave {
        user: User,
    },
    Report {
        reply: oneshot::Sender<Value>,
    },
    /// Début de la mesure : oublie les délais de la mise en place.
    Reset,
}

enum ScreenCommand {
    StartShare {
        user: User,
        reply: Reply,
    },
    Watch {
        user: User,
        target: User,
        reply: Reply,
    },
    Unwatch {
        user: User,
    },
    Offer {
        user: User,
        sdp: String,
        reply: Reply,
    },
    Leave {
        user: User,
    },
    Report {
        reply: oneshot::Sender<Value>,
    },
}

fn main() -> anyhow::Result<()> {
    let args = Args::parse();
    let runtime = tokio::runtime::Runtime::new()?;
    runtime.block_on(serve(args))
}

async fn serve(args: Args) -> anyhow::Result<()> {
    let socket = Arc::new(UdpSocket::bind(args.udp).await?);
    let udp = socket.local_addr()?;
    let listener = TcpListener::bind(args.signal).await?;
    println!("SIGNAL {}", listener.local_addr()?);
    println!("UDP {udp}");
    println!(
        "send_buffer_video={} reorder_video={} max_viewers={:?}",
        args.send_buffer_video, args.reorder_video, args.max_viewers
    );
    let crypto = Arc::new(str0m::crypto::from_feature_flags());
    let counters = Arc::new(RecvCounters::default());
    let (routes, routes_rx) = mpsc::unbounded_channel();
    let (voice_dg, voice_dg_rx) = mpsc::channel(DATAGRAM_QUEUE);
    let (screen_dg, screen_dg_rx) = mpsc::channel(DATAGRAM_QUEUE);
    let (voice_cmd, voice_cmd_rx) = mpsc::channel(1024);
    let (screen_cmd, screen_cmd_rx) = mpsc::channel(1024);
    tokio::spawn(receive_loop(
        Arc::clone(&socket),
        routes_rx,
        voice_dg,
        screen_dg,
        Arc::clone(&counters),
    ));
    let common = Common {
        socket: Arc::clone(&socket),
        crypto,
        candidate: udp,
        routes,
        send_errors: 0,
        events: Vec::new(),
    };
    let voice = VoiceTask {
        common: common.clone_fresh(),
        peers: HashMap::new(),
        channel_of: HashMap::new(),
        members: HashMap::new(),
        queue: VecDeque::new(),
        delays_us: Vec::new(),
        frames_in: 0,
        writes: 0,
    };
    tokio::spawn(voice.run(voice_dg_rx, voice_cmd_rx));
    let screen = ScreenTask {
        common,
        send_buffer_video: args.send_buffer_video,
        reorder_video: args.reorder_video,
        max_viewers: args.max_viewers,
        peers: HashMap::new(),
        shares: HashMap::new(),
        watching: HashMap::new(),
        stats: ScreenStats::default(),
    };
    tokio::spawn(screen.run(screen_dg_rx, screen_cmd_rx));
    loop {
        let (stream, _) = listener.accept().await?;
        let _ = stream.set_nodelay(true);
        tokio::spawn(signal_connection(
            stream,
            voice_cmd.clone(),
            screen_cmd.clone(),
            Arc::clone(&counters),
        ));
    }
}

// ---------------------------------------------------------------------------
// Boucle de réception et démultiplexage

async fn receive_loop(
    socket: Arc<UdpSocket>,
    mut routes: mpsc::UnboundedReceiver<Route>,
    voice: mpsc::Sender<Datagram>,
    screen: mpsc::Sender<Datagram>,
    counters: Arc<RecvCounters>,
) {
    let mut ufrags: HashMap<String, Key> = HashMap::new();
    let mut known: HashMap<SocketAddr, Key> = HashMap::new();
    let mut buffer = vec![0u8; DATAGRAM_BUFFER];
    loop {
        tokio::select! {
            biased;
            route = routes.recv() => match route {
                None => break,
                Some(Route::Register(ufrag, key)) => {
                    ufrags.insert(ufrag, key);
                }
                Some(Route::Forget(key)) => {
                    ufrags.retain(|_, k| *k != key);
                    known.retain(|_, k| *k != key);
                }
            },
            received = socket.recv_from(&mut buffer) => {
                let Ok((length, source)) = received else { continue };
                let at = Instant::now();
                let data = &buffer[..length];
                let by_stun = stun_ufrag(data).and_then(|ufrag| ufrags.get(ufrag).copied());
                let key = match by_stun {
                    Some(key) => {
                        known.insert(source, key);
                        Some(key)
                    }
                    None => known.get(&source).copied(),
                };
                let Some(key) = key else {
                    counters.unrouted.fetch_add(1, Ordering::Relaxed);
                    continue;
                };
                let datagram = Datagram { user: key.user, at, source, data: data.to_vec() };
                let (target, seen, dropped) = match key.session {
                    Session::Voice => (&voice, &counters.voice, &counters.voice_dropped),
                    Session::Screen => (&screen, &counters.screen, &counters.screen_dropped),
                };
                seen.fetch_add(1, Ordering::Relaxed);
                if target.try_send(datagram).is_err() {
                    dropped.fetch_add(1, Ordering::Relaxed);
                }
            }
        }
    }
}

/// `ufrag` du serveur dans une requête STUN (USERNAME = « serveur:client »).
fn stun_ufrag(data: &[u8]) -> Option<&str> {
    if data.len() < 20 || data[0] & 0xC0 != 0 || data[4..8] != [0x21, 0x12, 0xA4, 0x42] {
        return None;
    }
    let mut position = 20;
    while position + 4 <= data.len() {
        let kind = u16::from_be_bytes([data[position], data[position + 1]]);
        let length = usize::from(u16::from_be_bytes([data[position + 2], data[position + 3]]));
        let value = data.get(position + 4..position + 4 + length)?;
        if kind == 0x0006 {
            return std::str::from_utf8(value).ok()?.split(':').next();
        }
        position += 4 + length.div_ceil(4) * 4;
    }
    None
}

/// `ufrag` local écrit dans une réponse SDP.
fn sdp_ufrag(sdp: &str) -> Option<String> {
    sdp.lines()
        .find_map(|line| line.strip_prefix("a=ice-ufrag:"))
        .map(|ufrag| ufrag.trim().to_string())
}

// ---------------------------------------------------------------------------
// Partie commune aux deux tâches

struct Common {
    socket: Arc<UdpSocket>,
    crypto: Arc<CryptoProvider>,
    candidate: SocketAddr,
    routes: mpsc::UnboundedSender<Route>,
    send_errors: u64,
    events: Vec<Event>,
}

impl Common {
    fn clone_fresh(&self) -> Self {
        Self {
            socket: Arc::clone(&self.socket),
            crypto: Arc::clone(&self.crypto),
            candidate: self.candidate,
            routes: self.routes.clone(),
            send_errors: 0,
            events: Vec::new(),
        }
    }

    /// Ouvre une session ICE-lite sur l'offre du client ; rend la session
    /// et la réponse, et inscrit son `ufrag` dans la table de routage.
    fn open(
        &self,
        key: Key,
        config: RtcConfig,
        offer: &str,
        now: Instant,
    ) -> Result<(Conn, String), String> {
        let mut rtc = config
            .set_crypto_provider(Arc::clone(&self.crypto))
            .set_ice_lite(true)
            .build(now);
        let candidate = Candidate::host(self.candidate, "udp").map_err(|e| e.to_string())?;
        rtc.add_local_candidate(candidate);
        let offer =
            str0m::change::SdpOffer::from_sdp_string(offer).map_err(|e| format!("offre : {e}"))?;
        let answer = rtc
            .sdp_api()
            .accept_offer(offer)
            .map_err(|e| format!("offre refusée : {e}"))?
            .to_sdp_string();
        let ufrag = sdp_ufrag(&answer).ok_or("réponse sans ice-ufrag")?;
        let _ = self.routes.send(Route::Register(ufrag, key));
        let conn = Conn {
            rtc,
            candidate: self.candidate,
            deadline: now,
            connected: false,
        };
        Ok((conn, answer))
    }

    /// Vide les sorties d'une session ; ses événements vont dans `events`.
    fn poll(&mut self, conn: &mut Conn) {
        while conn.rtc.is_alive() {
            match conn.rtc.poll_output() {
                Ok(Output::Timeout(deadline)) => {
                    conn.deadline = deadline;
                    return;
                }
                Ok(Output::Transmit(transmit)) => {
                    if self
                        .socket
                        .try_send_to(&transmit.contents, transmit.destination)
                        .is_err()
                    {
                        self.send_errors += 1;
                    }
                }
                Ok(Output::Event(event)) => {
                    match &event {
                        Event::Connected => conn.connected = true,
                        Event::IceConnectionStateChange(IceConnectionState::Disconnected) => {
                            conn.rtc.disconnect();
                        }
                        _ => {}
                    }
                    self.events.push(event);
                }
                Err(_) => conn.rtc.disconnect(),
            }
        }
    }
}

/// Session WebRTC côté serveur.
struct Conn {
    rtc: Rtc,
    candidate: SocketAddr,
    deadline: Instant,
    connected: bool,
}

impl Conn {
    fn handle(&mut self, input: Input) {
        if self.rtc.handle_input(input).is_err() {
            self.rtc.disconnect();
        }
    }

    fn receive(&mut self, datagram: &Datagram) {
        if let Ok(receive) = Receive::new(
            Protocol::Udp,
            datagram.source,
            self.candidate,
            &datagram.data,
        ) {
            self.handle(Input::Receive(datagram.at, receive));
        }
    }
}

/// Lignes `m=` d'une offre.
fn media_lines(sdp: &str) -> impl Iterator<Item = &str> {
    sdp.lines().filter(|line| line.starts_with("m="))
}

fn percentile(sorted: &[u32], p: f64) -> u32 {
    if sorted.is_empty() {
        return 0;
    }
    let rank = ((sorted.len() as f64) * p).ceil() as usize;
    sorted[rank.clamp(1, sorted.len()) - 1]
}

// ---------------------------------------------------------------------------
// Tâche « voix »

struct VoicePeer {
    conn: Conn,
    incoming: Option<Mid>,
    free: VecDeque<Mid>,
    routes: HashMap<User, Mid>,
}

struct VoiceTask {
    common: Common,
    peers: HashMap<User, VoicePeer>,
    channel_of: HashMap<User, u32>,
    members: HashMap<u32, Vec<User>>,
    queue: VecDeque<(User, MediaData)>,
    /// Délai de relais dans le serveur : arrivée du datagramme dans la
    /// boucle de réception → trame écrite et chiffrée vers tous les auditeurs.
    delays_us: Vec<u32>,
    frames_in: u64,
    writes: u64,
}

impl VoiceTask {
    async fn run(
        mut self,
        mut datagrams: mpsc::Receiver<Datagram>,
        mut commands: mpsc::Receiver<VoiceCommand>,
    ) {
        loop {
            let deadline = self
                .peers
                .values()
                .map(|peer| peer.conn.deadline)
                .min()
                .unwrap_or_else(|| Instant::now() + IDLE_WAKEUP);
            tokio::select! {
                datagram = datagrams.recv() => {
                    let Some(datagram) = datagram else { break };
                    self.receive(&datagram);
                    while let Ok(datagram) = datagrams.try_recv() {
                        self.receive(&datagram);
                    }
                }
                command = commands.recv() => {
                    let Some(command) = command else { break };
                    self.execute(command);
                }
                () = tokio::time::sleep_until(deadline.into()) => self.tick(Instant::now()),
            }
        }
    }

    fn execute(&mut self, command: VoiceCommand) {
        match command {
            VoiceCommand::Join { user, channel } => {
                self.channel_of.insert(user, channel);
                self.members.entry(channel).or_default().push(user);
            }
            VoiceCommand::Offer { user, sdp, reply } => {
                let result = self.offer(user, &sdp);
                let _ = reply.send(result);
                self.poll_user(user);
                self.drain();
            }
            VoiceCommand::Leave { user } => {
                if let Some(mut peer) = self.peers.remove(&user) {
                    peer.conn.rtc.disconnect();
                }
                let _ = self.common.routes.send(Route::Forget(Key {
                    user,
                    session: Session::Voice,
                }));
                if let Some(channel) = self.channel_of.remove(&user)
                    && let Some(members) = self.members.get_mut(&channel)
                {
                    members.retain(|member| *member != user);
                }
            }
            VoiceCommand::Reset => self.delays_us.clear(),
            VoiceCommand::Report { reply } => {
                let mut sorted = self.delays_us.clone();
                sorted.sort_unstable();
                let _ = reply.send(json!({
                    "frames_in": self.frames_in,
                    "writes": self.writes,
                    "send_errors": self.common.send_errors,
                    "relay_samples": sorted.len(),
                    "relay_p50_us": percentile(&sorted, 0.50),
                    "relay_p95_us": percentile(&sorted, 0.95),
                    "relay_p99_us": percentile(&sorted, 0.99),
                    "relay_max_us": sorted.last().copied().unwrap_or(0),
                }));
            }
        }
    }

    fn offer(&mut self, user: User, sdp: &str) -> Result<Value, String> {
        if !media_lines(sdp).all(|line| line.starts_with("m=audio ")) {
            return Err("session voix : audio seulement".into());
        }
        if self.peers.contains_key(&user) {
            return Err("renégociation hors prototype".into());
        }
        let key = Key {
            user,
            session: Session::Voice,
        };
        let config = Rtc::builder().clear_codecs().enable_opus(true, false);
        let (conn, answer) = self.common.open(key, config, sdp, Instant::now())?;
        self.peers.insert(
            user,
            VoicePeer {
                conn,
                incoming: None,
                free: VecDeque::new(),
                routes: HashMap::new(),
            },
        );
        Ok(json!({ "t": "answer", "session": "voice", "sdp": answer }))
    }

    fn receive(&mut self, datagram: &Datagram) {
        let Some(peer) = self.peers.get_mut(&datagram.user) else {
            return;
        };
        peer.conn.receive(datagram);
        self.poll_user(datagram.user);
        self.drain();
    }

    fn tick(&mut self, now: Instant) {
        let due: Vec<User> = self
            .peers
            .iter()
            .filter(|(_, peer)| peer.conn.deadline <= now)
            .map(|(user, _)| *user)
            .collect();
        for user in due {
            if let Some(peer) = self.peers.get_mut(&user) {
                peer.conn.handle(Input::Timeout(now));
            }
            self.poll_user(user);
        }
        self.drain();
        self.peers.retain(|_, peer| peer.conn.rtc.is_alive());
    }

    fn poll_user(&mut self, user: User) {
        let Some(peer) = self.peers.get_mut(&user) else {
            return;
        };
        self.common.poll(&mut peer.conn);
        for event in self.common.events.drain(..) {
            match event {
                Event::MediaAdded(added) => match added.direction {
                    Direction::RecvOnly | Direction::SendRecv if peer.incoming.is_none() => {
                        peer.incoming = Some(added.mid);
                    }
                    Direction::SendOnly => peer.free.push_back(added.mid),
                    _ => {}
                },
                Event::MediaData(data)
                    if Some(data.mid) == peer.incoming && data.data.len() <= MAX_OPUS_BYTES =>
                {
                    self.queue.push_back((user, data));
                }
                _ => {}
            }
        }
    }

    /// Relaie chaque trame reçue aux autres membres du canal.
    fn drain(&mut self) {
        while let Some((source, frame)) = self.queue.pop_front() {
            self.frames_in += 1;
            let Some(channel) = self.channel_of.get(&source) else {
                continue;
            };
            let listeners: Vec<User> = self
                .members
                .get(channel)
                .into_iter()
                .flatten()
                .copied()
                .filter(|member| *member != source)
                .collect();
            for listener in listeners {
                if self.write(listener, source, &frame) {
                    self.writes += 1;
                }
                self.poll_user(listener);
            }
            let delay = frame.network_time.elapsed().as_micros();
            self.delays_us
                .push(u32::try_from(delay).unwrap_or(u32::MAX));
        }
    }

    fn write(&mut self, listener: User, source: User, frame: &MediaData) -> bool {
        let Some(peer) = self.peers.get_mut(&listener) else {
            return false;
        };
        if !peer.conn.connected {
            return false;
        }
        let mid = match peer.routes.get(&source) {
            Some(mid) => *mid,
            None => {
                let Some(mid) = peer.free.pop_front() else {
                    return false;
                };
                peer.routes.insert(source, mid);
                mid
            }
        };
        let Some(writer) = peer.conn.rtc.writer(mid) else {
            return false;
        };
        let Some(pt) = writer.match_params(frame.params) else {
            return false;
        };
        writer
            .write(pt, frame.network_time, frame.time, Arc::clone(&frame.data))
            .is_ok()
    }
}

// ---------------------------------------------------------------------------
// Tâche « écran »

#[derive(Default)]
struct ScreenPeer {
    video_in: Option<Mid>,
    audio_in: Option<Mid>,
    video_out: Option<Mid>,
    audio_out: Option<Mid>,
    /// Spectateur rattaché à un partage, en attente d'une image clé.
    need_keyframe: bool,
}

struct ScreenConn {
    conn: Conn,
    peer: ScreenPeer,
}

#[derive(Default)]
struct Share {
    viewers: Vec<User>,
    last_request: Option<Instant>,
    pending_request: bool,
}

#[derive(Default)]
struct ScreenStats {
    video_frames_in: u64,
    video_bytes_in: u64,
    keyframes_in: u64,
    noncontiguous_in: u64,
    audio_frames_in: u64,
    video_writes: u64,
    video_bytes_out: u64,
    audio_writes: u64,
    skipped_waiting_keyframe: u64,
    keyframe_asks: u64,
    keyframe_requests_sent: u64,
    viewer_plis: u64,
    write_errors: u64,
    switches: u64,
    refused_full: u64,
}

struct ScreenTask {
    common: Common,
    send_buffer_video: usize,
    reorder_video: usize,
    max_viewers: Option<usize>,
    peers: HashMap<User, ScreenConn>,
    shares: HashMap<User, Share>,
    watching: HashMap<User, User>,
    stats: ScreenStats,
}

/// Une trame H.264 (Annex B) contient-elle une image clé (IDR ou SPS) ?
fn annexb_keyframe(data: &[u8]) -> bool {
    data.windows(4)
        .any(|w| w[0] == 0 && w[1] == 0 && w[2] == 1 && matches!(w[3] & 0x1F, 5 | 7))
}

impl ScreenTask {
    async fn run(
        mut self,
        mut datagrams: mpsc::Receiver<Datagram>,
        mut commands: mpsc::Receiver<ScreenCommand>,
    ) {
        loop {
            let deadline = self.next_deadline();
            tokio::select! {
                datagram = datagrams.recv() => {
                    let Some(datagram) = datagram else { break };
                    self.receive(&datagram);
                    while let Ok(datagram) = datagrams.try_recv() {
                        self.receive(&datagram);
                    }
                }
                command = commands.recv() => {
                    let Some(command) = command else { break };
                    self.execute(command);
                }
                () = tokio::time::sleep_until(deadline.into()) => self.tick(Instant::now()),
            }
            self.send_keyframe_requests(Instant::now());
        }
    }

    fn next_deadline(&self) -> Instant {
        let sessions = self.peers.values().map(|peer| peer.conn.deadline);
        let requests = self
            .shares
            .values()
            .filter(|share| share.pending_request)
            .filter_map(|share| share.last_request.map(|at| at + KEYFRAME_INTERVAL));
        sessions
            .chain(requests)
            .min()
            .unwrap_or_else(|| Instant::now() + IDLE_WAKEUP)
    }

    fn execute(&mut self, command: ScreenCommand) {
        match command {
            ScreenCommand::StartShare { user, reply } => {
                self.shares.entry(user).or_default();
                let _ = reply.send(Ok(json!({ "t": "ok" })));
            }
            ScreenCommand::Watch {
                user,
                target,
                reply,
            } => {
                let result = self.watch(user, target);
                let _ = reply.send(result);
            }
            ScreenCommand::Unwatch { user } => self.detach(user),
            ScreenCommand::Offer { user, sdp, reply } => {
                let result = self.offer(user, &sdp);
                let _ = reply.send(result);
                self.poll_user(user);
            }
            ScreenCommand::Leave { user } => {
                self.detach(user);
                self.shares.remove(&user);
                if let Some(mut peer) = self.peers.remove(&user) {
                    peer.conn.rtc.disconnect();
                }
                let _ = self.common.routes.send(Route::Forget(Key {
                    user,
                    session: Session::Screen,
                }));
            }
            ScreenCommand::Report { reply } => {
                let s = &self.stats;
                let _ = reply.send(json!({
                    "video_frames_in": s.video_frames_in,
                    "video_bytes_in": s.video_bytes_in,
                    "keyframes_in": s.keyframes_in,
                    "noncontiguous_in": s.noncontiguous_in,
                    "audio_frames_in": s.audio_frames_in,
                    "video_writes": s.video_writes,
                    "video_bytes_out": s.video_bytes_out,
                    "audio_writes": s.audio_writes,
                    "skipped_waiting_keyframe": s.skipped_waiting_keyframe,
                    "keyframe_asks": s.keyframe_asks,
                    "keyframe_requests_sent": s.keyframe_requests_sent,
                    "viewer_plis": s.viewer_plis,
                    "write_errors": s.write_errors,
                    "switches": s.switches,
                    "refused_full": s.refused_full,
                    "send_errors": self.common.send_errors,
                }));
            }
        }
    }

    fn watch(&mut self, user: User, target: User) -> Result<Value, String> {
        if user == target || !self.shares.contains_key(&target) {
            return Err("not_found".into());
        }
        if self.watching.get(&user) == Some(&target) {
            return Ok(json!({ "t": "ok" }));
        }
        if let Some(limit) = self.max_viewers
            && self
                .shares
                .get(&target)
                .is_some_and(|share| share.viewers.len() >= limit)
        {
            self.stats.refused_full += 1;
            return Err("share_full".into());
        }
        if self.watching.contains_key(&user) {
            self.stats.switches += 1;
        }
        self.detach(user);
        self.watching.insert(user, target);
        if let Some(share) = self.shares.get_mut(&target) {
            share.viewers.push(user);
        }
        if let Some(peer) = self.peers.get_mut(&user) {
            peer.peer.need_keyframe = true;
            if peer.conn.connected {
                self.ask_keyframe(target);
            }
        }
        Ok(json!({ "t": "ok" }))
    }

    /// Le spectateur ne regarde plus rien ; ses pistes restent négociées.
    fn detach(&mut self, user: User) {
        if let Some(previous) = self.watching.remove(&user)
            && let Some(share) = self.shares.get_mut(&previous)
        {
            share.viewers.retain(|viewer| *viewer != user);
        }
    }

    fn offer(&mut self, user: User, sdp: &str) -> Result<Value, String> {
        let lines: Vec<&str> = media_lines(sdp).collect();
        let allowed = lines
            .iter()
            .all(|line| line.starts_with("m=video ") || line.starts_with("m=audio "));
        if !allowed || lines.len() > 4 {
            return Err("session écran : 4 lignes audio ou vidéo au plus".into());
        }
        if self.peers.contains_key(&user) {
            return Err("renégociation hors prototype".into());
        }
        let key = Key {
            user,
            session: Session::Screen,
        };
        let mut config = Rtc::builder()
            .clear_codecs()
            .set_send_buffer_video(self.send_buffer_video)
            .set_reordering_size_video(self.reorder_video);
        config.codec_config().add_h264(
            Pt::from(H264_PT),
            Some(Pt::from(H264_RTX_PT)),
            true,
            H264_PROFILE,
        );
        let config = config.enable_opus(true, false);
        let (conn, answer) = self.common.open(key, config, sdp, Instant::now())?;
        let peer = ScreenPeer {
            need_keyframe: true,
            ..ScreenPeer::default()
        };
        self.peers.insert(user, ScreenConn { conn, peer });
        Ok(json!({ "t": "answer", "session": "screen", "sdp": answer }))
    }

    fn receive(&mut self, datagram: &Datagram) {
        let Some(peer) = self.peers.get_mut(&datagram.user) else {
            return;
        };
        peer.conn.receive(datagram);
        self.poll_user(datagram.user);
    }

    fn tick(&mut self, now: Instant) {
        let due: Vec<User> = self
            .peers
            .iter()
            .filter(|(_, peer)| peer.conn.deadline <= now)
            .map(|(user, _)| *user)
            .collect();
        for user in due {
            if let Some(peer) = self.peers.get_mut(&user) {
                peer.conn.handle(Input::Timeout(now));
            }
            self.poll_user(user);
        }
        self.peers.retain(|_, peer| peer.conn.rtc.is_alive());
    }

    fn poll_user(&mut self, user: User) {
        let Some(screen) = self.peers.get_mut(&user) else {
            return;
        };
        let was_connected = screen.conn.connected;
        self.common.poll(&mut screen.conn);
        let mut frames = Vec::new();
        let mut viewer_pli = false;
        for event in self.common.events.drain(..) {
            let peer = &mut screen.peer;
            match event {
                Event::MediaAdded(added) => {
                    let slot = match (added.kind, added.direction) {
                        (MediaKind::Video, Direction::RecvOnly) => &mut peer.video_in,
                        (MediaKind::Audio, Direction::RecvOnly) => &mut peer.audio_in,
                        (MediaKind::Video, Direction::SendOnly) => &mut peer.video_out,
                        (MediaKind::Audio, Direction::SendOnly) => &mut peer.audio_out,
                        _ => continue,
                    };
                    slot.get_or_insert(added.mid);
                }
                Event::MediaData(data) => frames.push(data),
                Event::KeyframeRequest(request) if Some(request.mid) == peer.video_out => {
                    viewer_pli = true;
                }
                _ => {}
            }
        }
        let became_connected = !was_connected && screen.conn.connected;
        let (video_in, audio_in) = (screen.peer.video_in, screen.peer.audio_in);
        if viewer_pli {
            self.stats.viewer_plis += 1;
        }
        if (became_connected || viewer_pli)
            && let Some(target) = self.watching.get(&user).copied()
        {
            self.ask_keyframe(target);
        }
        for frame in frames {
            if Some(frame.mid) == video_in {
                self.relay_video(user, &frame);
            } else if Some(frame.mid) == audio_in && frame.data.len() <= MAX_OPUS_BYTES {
                self.relay_audio(user, &frame);
            }
        }
    }

    fn relay_video(&mut self, sharer: User, frame: &MediaData) {
        let keyframe = annexb_keyframe(&frame.data);
        self.stats.video_frames_in += 1;
        self.stats.video_bytes_in += frame.data.len() as u64;
        if keyframe {
            self.stats.keyframes_in += 1;
        }
        if !frame.contiguous {
            self.stats.noncontiguous_in += 1;
        }
        let viewers = match self.shares.get(&sharer) {
            Some(share) => share.viewers.clone(),
            None => return,
        };
        for &viewer in &viewers {
            let Some(screen) = self.peers.get_mut(&viewer) else {
                continue;
            };
            let (Some(mid), true) = (screen.peer.video_out, screen.conn.connected) else {
                continue;
            };
            if screen.peer.need_keyframe {
                if !keyframe {
                    self.stats.skipped_waiting_keyframe += 1;
                    continue;
                }
                screen.peer.need_keyframe = false;
            }
            if write_frame(&mut screen.conn, mid, frame) {
                self.stats.video_writes += 1;
                self.stats.video_bytes_out += frame.data.len() as u64;
            } else {
                self.stats.write_errors += 1;
            }
            self.poll_user(viewer);
        }
        // Une image clé arrivée sert tous les spectateurs déjà prêts : une
        // demande en attente n'est gardée que pour ceux qui attendent encore.
        if keyframe {
            let waiting = viewers.iter().any(|viewer| {
                self.peers
                    .get(viewer)
                    .is_some_and(|screen| screen.conn.connected && screen.peer.need_keyframe)
            });
            if let Some(share) = self.shares.get_mut(&sharer) {
                share.pending_request = waiting;
            }
        }
    }

    fn relay_audio(&mut self, sharer: User, frame: &MediaData) {
        self.stats.audio_frames_in += 1;
        let viewers = match self.shares.get(&sharer) {
            Some(share) => share.viewers.clone(),
            None => return,
        };
        for viewer in viewers {
            let Some(screen) = self.peers.get_mut(&viewer) else {
                continue;
            };
            let (Some(mid), true, false) = (
                screen.peer.audio_out,
                screen.conn.connected,
                screen.peer.need_keyframe,
            ) else {
                continue;
            };
            if write_frame(&mut screen.conn, mid, frame) {
                self.stats.audio_writes += 1;
            } else {
                self.stats.write_errors += 1;
            }
            self.poll_user(viewer);
        }
    }

    /// Une image clé est voulue pour ce partage ; envoyée tout de suite ou
    /// à la fin de l'intervalle minimal.
    fn ask_keyframe(&mut self, sharer: User) {
        self.stats.keyframe_asks += 1;
        if let Some(share) = self.shares.get_mut(&sharer) {
            share.pending_request = true;
        }
    }

    fn send_keyframe_requests(&mut self, now: Instant) {
        let due: Vec<User> = self
            .shares
            .iter()
            .filter(|(_, share)| {
                share.pending_request
                    && share
                        .last_request
                        .is_none_or(|at| now.duration_since(at) >= KEYFRAME_INTERVAL)
            })
            .map(|(user, _)| *user)
            .collect();
        for sharer in due {
            let Some(screen) = self.peers.get_mut(&sharer) else {
                continue;
            };
            let Some(mid) = screen.peer.video_in else {
                continue;
            };
            let sent = screen.conn.rtc.writer(mid).is_some_and(|mut writer| {
                writer
                    .request_keyframe(None, KeyframeRequestKind::Pli)
                    .is_ok()
            });
            if sent {
                self.stats.keyframe_requests_sent += 1;
                if let Some(share) = self.shares.get_mut(&sharer) {
                    share.pending_request = false;
                    share.last_request = Some(now);
                }
                self.poll_user(sharer);
            }
        }
    }
}

/// Écrit une trame reçue d'un partageur sur la piste d'un spectateur, sans
/// la copier (charge utile partagée).
fn write_frame(conn: &mut Conn, mid: Mid, frame: &MediaData) -> bool {
    let Some(writer) = conn.rtc.writer(mid) else {
        return false;
    };
    let Some(pt) = writer.match_params(frame.params) else {
        return false;
    };
    writer
        .write(pt, frame.network_time, frame.time, Arc::clone(&frame.data))
        .is_ok()
}

// ---------------------------------------------------------------------------
// Signalisation

async fn signal_connection(
    stream: TcpStream,
    voice: mpsc::Sender<VoiceCommand>,
    screen: mpsc::Sender<ScreenCommand>,
    counters: Arc<RecvCounters>,
) {
    let (read, mut write) = stream.into_split();
    let mut lines = BufReader::new(read).lines();
    let mut user: Option<User> = None;
    // Sessions ouvertes par cette connexion : seules elles sont fermées à
    // sa fin (un même utilisateur peut venir de deux processus de charge).
    let (mut used_voice, mut used_screen) = (false, false);
    while let Ok(Some(line)) = lines.next_line().await {
        let reply = match serde_json::from_str::<Value>(&line) {
            Ok(message) => {
                match message["t"].as_str() {
                    Some("join") => used_voice = true,
                    Some("start_share" | "watch") => used_screen = true,
                    Some("offer") if message["session"] == "voice" => used_voice = true,
                    Some("offer") => used_screen = true,
                    _ => {}
                }
                handle_signal(&message, &mut user, &voice, &screen, &counters).await
            }
            Err(error) => Err(format!("JSON : {error}")),
        };
        let reply = match reply {
            Ok(Value::Null) => continue,
            Ok(value) => value,
            Err(error) => json!({ "t": "error", "error": error }),
        };
        let mut text = reply.to_string();
        text.push('\n');
        if write.write_all(text.as_bytes()).await.is_err() {
            break;
        }
    }
    if let Some(user) = user {
        if used_voice {
            let _ = voice.send(VoiceCommand::Leave { user }).await;
        }
        if used_screen {
            let _ = screen.send(ScreenCommand::Leave { user }).await;
        }
    }
}

async fn ask(
    send: impl std::future::Future<Output = bool>,
    response: oneshot::Receiver<Result<Value, String>>,
) -> Result<Value, String> {
    if !send.await {
        return Err("tâche arrêtée".into());
    }
    response.await.map_err(|_| "tâche arrêtée".to_string())?
}

async fn handle_signal(
    message: &Value,
    user: &mut Option<User>,
    voice: &mpsc::Sender<VoiceCommand>,
    screen: &mpsc::Sender<ScreenCommand>,
    counters: &RecvCounters,
) -> Result<Value, String> {
    let kind = message["t"].as_str().unwrap_or_default();
    if kind == "hello" {
        *user = message["user"].as_u64();
        return Ok(Value::Null);
    }
    if kind == "reset" {
        let _ = voice.send(VoiceCommand::Reset).await;
        return Ok(json!({ "t": "ok" }));
    }
    if kind == "report" {
        return report(voice, screen, counters).await;
    }
    let me = user.ok_or("hello d'abord")?;
    match kind {
        "join" => {
            let channel = message["channel"].as_u64().unwrap_or_default();
            let channel = u32::try_from(channel).map_err(|_| "canal")?;
            let _ = voice.send(VoiceCommand::Join { user: me, channel }).await;
            Ok(Value::Null)
        }
        "offer" => {
            let sdp = message["sdp"].as_str().ok_or("sdp")?.to_string();
            let (reply, response) = oneshot::channel();
            match message["session"].as_str() {
                Some("voice") => {
                    let command = VoiceCommand::Offer {
                        user: me,
                        sdp,
                        reply,
                    };
                    ask(async { voice.send(command).await.is_ok() }, response).await
                }
                Some("screen") => {
                    let command = ScreenCommand::Offer {
                        user: me,
                        sdp,
                        reply,
                    };
                    ask(async { screen.send(command).await.is_ok() }, response).await
                }
                _ => Err("session inconnue".into()),
            }
        }
        "start_share" => {
            let (reply, response) = oneshot::channel();
            let command = ScreenCommand::StartShare { user: me, reply };
            ask(async { screen.send(command).await.is_ok() }, response).await
        }
        "watch" => {
            let target = message["user"].as_u64().ok_or("user")?;
            let (reply, response) = oneshot::channel();
            let command = ScreenCommand::Watch {
                user: me,
                target,
                reply,
            };
            ask(async { screen.send(command).await.is_ok() }, response).await
        }
        "unwatch" => {
            let _ = screen.send(ScreenCommand::Unwatch { user: me }).await;
            Ok(Value::Null)
        }
        other => Err(format!("message inconnu : {other}")),
    }
}

async fn report(
    voice: &mpsc::Sender<VoiceCommand>,
    screen: &mpsc::Sender<ScreenCommand>,
    counters: &RecvCounters,
) -> Result<Value, String> {
    let (voice_reply, voice_report) = oneshot::channel();
    let (screen_reply, screen_report) = oneshot::channel();
    voice
        .send(VoiceCommand::Report { reply: voice_reply })
        .await
        .map_err(|_| "voix arrêtée")?;
    screen
        .send(ScreenCommand::Report {
            reply: screen_reply,
        })
        .await
        .map_err(|_| "écran arrêté")?;
    let voice = voice_report.await.map_err(|_| "voix arrêtée")?;
    let screen = screen_report.await.map_err(|_| "écran arrêté")?;
    let load = |counter: &AtomicU64| counter.load(Ordering::Relaxed);
    let report = json!({
        "t": "report",
        "receive_loop": {
            "voice_datagrams": load(&counters.voice),
            "screen_datagrams": load(&counters.screen),
            "voice_dropped": load(&counters.voice_dropped),
            "screen_dropped": load(&counters.screen_dropped),
            "unrouted": load(&counters.unrouted),
        },
        "voice": voice,
        "screen": screen,
    });
    println!("REPORT {report}");
    Ok(report)
}
