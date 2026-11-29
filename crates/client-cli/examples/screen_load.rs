//! Prototype T19 (jetable, branche de prototype) : charge du relais
//! `screen_relay` (exemple du serveur).
//!
//! En même temps :
//! - la charge audio du test de charge : 50 clients, 5 canaux, 5 locuteurs
//!   par canal, trames de 20 ms au débit du canal (64 kbit/s), pertes et
//!   délai de relais mesurés comme dans `disvoice-cli loadtest` ;
//! - 3 partages d'écran synthétiques (H.264 Annex B factice, 6 Mbit/s,
//!   30 images par seconde, son du partage en Opus factice à 128 kbit/s) ;
//! - 10 spectateurs par partage, pris parmi les 50 clients vocaux : chacun a
//!   donc deux sessions WebRTC (voix et écran), sur deux sockets locales.
//!
//! Déroulé : tout le monde entre et s'entend, les partageurs émettent ;
//! mesure de `--seconds` ; à `--watch-after` s, les spectateurs envoient
//! `watch` puis ouvrent leur session écran (première image mesurée) ; à
//! mi-mesure, chacun passe au partage suivant sans renégocier (bascule
//! mesurée). La mémoire du serveur est relevée par `ps` sur `--server-pid`.
//!
//! ```text
//! cargo run --release -p disvoice-client-cli --example screen_load -- \
//!     --signal 127.0.0.1:47000 --server-pid <pid> --seconds 60
//! ```

use std::collections::{HashMap, HashSet};
use std::net::SocketAddr;
use std::path::PathBuf;
use std::process::Command;
use std::sync::Arc;
use std::sync::mpsc as std_mpsc;
use std::time::{Duration, Instant};

use anyhow::{Context, bail};
use clap::Parser;
use serde_json::{Value, json};
use str0m::change::{SdpAnswer, SdpPendingOffer};
use str0m::config::CryptoProvider;
use str0m::media::{Direction, Frequency, MediaData, MediaKind, MediaTime, Mid, Pt};
use str0m::net::{Protocol, Receive};
use str0m::{Candidate, Event, Input, Output, Rtc, RtcConfig};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::tcp::OwnedWriteHalf;
use tokio::net::{TcpStream, UdpSocket};
use tokio::sync::{mpsc, watch};
use tokio::task::JoinSet;

const DATAGRAM_BUFFER: usize = 2048;
const WARMUP_FLAG: u64 = 1 << 63;
const AUDIO_MAGIC: &[u8; 4] = b"DVSY";
const VIDEO_MAGIC: &[u8; 4] = b"DVV|";
const H264_PT: u8 = 108;
const H264_RTX_PT: u8 = 109;
const H264_PROFILE: u32 = 0x42e01f;
/// Son du partage : Opus stéréo à 128 kbit/s, trames de 20 ms.
const SHARE_AUDIO_BYTES: usize = 128_000 / 8 / 50;
/// Une image clé pèse autant que 3 images ordinaires.
const KEYFRAME_FACTOR: usize = 3;
/// Début de la fenêtre de débit, après le début de la mesure.
const RATE_WINDOW_START: Duration = Duration::from_secs(5);
const DRAIN: Duration = Duration::from_secs(2);

/// Ce que fait ce processus : tout, ou seulement une moitié (pour lancer
/// l'audio et la vidéo dans deux processus clients, en même temps).
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
enum Role {
    All,
    Audio,
    Video,
}

#[derive(Debug, Clone, Parser)]
struct Args {
    #[arg(long, value_enum, default_value_t = Role::All)]
    role: Role,
    #[arg(long, default_value = "127.0.0.1:47000")]
    signal: SocketAddr,
    #[arg(long, default_value_t = 50)]
    clients: usize,
    #[arg(long, default_value_t = 5)]
    channels: usize,
    #[arg(long, default_value_t = 5)]
    speakers_per_channel: usize,
    #[arg(long, default_value_t = 64)]
    audio_kbps: usize,
    /// Partages d'écran (0 : audio seul, mesure de référence).
    #[arg(long, default_value_t = 3)]
    shares: usize,
    #[arg(long, default_value_t = 10)]
    viewers_per_share: usize,
    #[arg(long, default_value_t = 6000)]
    video_kbps: usize,
    #[arg(long, default_value_t = 30)]
    fps: u64,
    /// Durée de la mesure audio, en secondes.
    #[arg(long, default_value_t = 60)]
    seconds: u64,
    /// Délai entre le début de la mesure et les `watch`.
    #[arg(long, default_value_t = 2)]
    watch_after: u64,
    #[arg(long, default_value_t = 90)]
    setup_timeout: u64,
    /// PID du serveur, pour relever sa mémoire.
    #[arg(long)]
    server_pid: Option<u32>,
    /// Horloges RTP différentes par partageur (0 : aucune ; 1 et 2 : deux
    /// jeux de décalages), pour éprouver le changement de source.
    #[arg(long, default_value_t = 0)]
    rtp_skew: u8,
    /// Datagrammes jetés (en %) à l'émission des partageurs et à la
    /// réception des spectateurs, session écran seulement.
    #[arg(long, default_value_t = 0.0)]
    loss_percent: f64,
    /// Fenêtre de réordonnancement vidéo de str0m chez le spectateur
    /// (paquets ; défaut de str0m : 30).
    #[arg(long, default_value_t = 30)]
    reorder_video: usize,
    /// Dossier où écrire les SDP d'un partageur et d'un spectateur.
    #[arg(long)]
    dump_sdp: Option<PathBuf>,
}

#[derive(Debug, Clone, Copy)]
struct Plan {
    index: usize,
    user: u64,
    channel: u32,
    members: usize,
    speaker: bool,
    share: bool,
    /// Partage regardé d'abord, puis après la bascule.
    watch: Option<(u64, u64)>,
}

struct Shared {
    args: Args,
    base: Instant,
    crypto: Arc<CryptoProvider>,
    speakers: HashMap<u32, Vec<u64>>,
}

impl Shared {
    fn now_us(&self) -> u64 {
        u64::try_from(self.base.elapsed().as_micros()).unwrap_or(u64::MAX)
    }
}

#[derive(Debug, Clone, Copy)]
enum Phase {
    Setup,
    Measure(Instant),
    Done,
}

fn main() -> anyhow::Result<()> {
    let args = Args::parse();
    let runtime = tokio::runtime::Runtime::new()?;
    runtime.block_on(orchestrate(args))
}

fn plans(args: &Args) -> anyhow::Result<Vec<Plan>> {
    let viewers = args.shares * args.viewers_per_share;
    if args.shares > 0 && viewers + args.shares > args.clients {
        bail!(
            "pas assez de clients pour {viewers} spectateurs et {} partageurs",
            args.shares
        );
    }
    let sharer_user = |share: usize| (args.clients - share) as u64;
    let all = (0..args.clients).map(|index| {
        let channel = (index % args.channels) as u32;
        let members = (0..args.clients)
            .filter(|other| other % args.channels == index % args.channels)
            .count();
        let share = args.shares > 0 && index >= args.clients - args.shares;
        let watch = (index < viewers).then(|| {
            let first = index % args.shares;
            (sharer_user(first), sharer_user((first + 1) % args.shares))
        });
        Plan {
            index,
            user: index as u64 + 1,
            channel,
            members,
            speaker: index / args.channels < args.speakers_per_channel,
            share,
            watch,
        }
    });
    Ok(match args.role {
        Role::All => all.collect(),
        Role::Audio => all
            .map(|plan| Plan {
                share: false,
                watch: None,
                ..plan
            })
            .collect(),
        Role::Video => all
            .filter(|plan| plan.share || plan.watch.is_some())
            .collect(),
    })
}

async fn orchestrate(args: Args) -> anyhow::Result<()> {
    let plans = plans(&args)?;
    let mut speakers: HashMap<u32, Vec<u64>> = HashMap::new();
    let voice_plans = plans.iter().filter(|_| args.role != Role::Video);
    for plan in voice_plans.filter(|plan| plan.speaker) {
        speakers.entry(plan.channel).or_default().push(plan.user);
    }
    let memory = args.server_pid.map(MemoryWatch::start);
    let shared = Arc::new(Shared {
        args: args.clone(),
        base: Instant::now(),
        crypto: Arc::new(str0m::crypto::from_feature_flags()),
        speakers,
    });
    let (phase, phase_rx) = watch::channel(Phase::Setup);
    let (ready_tx, mut ready) = mpsc::channel(plans.len());
    let mut tasks = JoinSet::new();
    for plan in &plans {
        tasks.spawn(run_user(
            *plan,
            Arc::clone(&shared),
            phase_rx.clone(),
            ready_tx.clone(),
        ));
    }
    drop(ready_tx);
    let started = Instant::now();
    let deadline = tokio::time::Instant::now() + Duration::from_secs(args.setup_timeout);
    let mut waiting: HashSet<usize> = plans.iter().map(|plan| plan.index).collect();
    while !waiting.is_empty() {
        tokio::select! {
            index = ready.recv() => {
                waiting.remove(&index.context("plus aucun client")?);
            }
            Some(ended) = tasks.join_next() => {
                ended??;
                bail!("un client s'est arrêté pendant la mise en place");
            }
            () = tokio::time::sleep_until(deadline) => {
                bail!("mise en place trop longue ; clients pas prêts : {waiting:?}");
            }
        }
    }
    println!(
        "Mise en place : {:.1} s ; mesure de {} s…",
        started.elapsed().as_secs_f64(),
        args.seconds
    );
    let measure_start = Instant::now();
    if let Some(memory) = &memory {
        memory.mark();
    }
    phase.send_replace(Phase::Measure(measure_start));
    // Délais internes du serveur : seulement ceux de la mesure.
    if args.role != Role::Video {
        server_request(args.signal, "reset").await?;
    }
    tokio::time::sleep(Duration::from_secs(args.seconds) + DRAIN).await;
    let measure_end = Instant::now();
    let server = server_report(args.signal).await?;
    phase.send_replace(Phase::Done);
    let mut results = Vec::new();
    while let Some(result) = tasks.join_next().await {
        results.push(result??);
    }
    results.sort_by_key(|result| result.plan.index);
    let memory = match memory {
        Some(memory) => Some(tokio::task::spawn_blocking(move || memory.finish()).await?),
        None => None,
    };
    if let Some(dir) = &args.dump_sdp {
        std::fs::create_dir_all(dir)?;
        for (name, sdp) in results.iter().flat_map(|r| &r.sdp_texts) {
            std::fs::write(dir.join(name), sdp)?;
        }
    }
    print_report(
        &args,
        &results,
        &server,
        memory.as_ref(),
        measure_end - measure_start,
    );
    Ok(())
}

async fn server_report(signal: SocketAddr) -> anyhow::Result<Value> {
    server_request(signal, "report").await
}

async fn server_request(signal: SocketAddr, kind: &str) -> anyhow::Result<Value> {
    let stream = TcpStream::connect(signal).await?;
    let (read, mut write) = stream.into_split();
    send_line(&mut write, json!({ "t": kind })).await?;
    let line = BufReader::new(read)
        .lines()
        .next_line()
        .await?
        .context("pas de rapport du serveur")?;
    Ok(serde_json::from_str(&line)?)
}

// ---------------------------------------------------------------------------
// Session WebRTC d'un client

struct ClientConn {
    rtc: Rtc,
    socket: UdpSocket,
    local: SocketAddr,
    deadline: Instant,
    connected: bool,
    pending: Option<SdpPendingOffer>,
    send_errors: u64,
    /// Pertes simulées : seuil sur 2^32 à l'émission et à la réception.
    drop_send: u32,
    drop_recv: u32,
    rng: u64,
    dropped: u64,
}

impl ClientConn {
    /// Pertes simulées sur cette session (en %).
    fn simulate_loss(&mut self, send_percent: f64, recv_percent: f64) {
        let threshold = |percent: f64| (percent / 100.0 * f64::from(u32::MAX)) as u32;
        self.drop_send = threshold(send_percent);
        self.drop_recv = threshold(recv_percent);
        self.rng = 0x9E37_79B9_7F4A_7C15 ^ u64::from(self.local.port());
    }

    /// Tirage xorshift64 : vrai si le datagramme est jeté.
    fn drops(&mut self, threshold: u32) -> bool {
        if threshold == 0 {
            return false;
        }
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 7;
        self.rng ^= self.rng << 17;
        let dropped = (self.rng >> 32) as u32 <= threshold;
        if dropped {
            self.dropped += 1;
        }
        dropped
    }

    /// Session et offre : une piste par entrée de `media`.
    async fn open(
        config: RtcConfig,
        crypto: &Arc<CryptoProvider>,
        media: &[(MediaKind, Direction)],
    ) -> anyhow::Result<(Self, String, Vec<Mid>)> {
        let socket = UdpSocket::bind("127.0.0.1:0").await?;
        let local = socket.local_addr()?;
        let now = Instant::now();
        let mut rtc = config.set_crypto_provider(Arc::clone(crypto)).build(now);
        rtc.add_local_candidate(Candidate::host(local, "udp")?);
        let mut changes = rtc.sdp_api();
        let mids = media
            .iter()
            .map(|(kind, direction)| changes.add_media(*kind, *direction, None, None, None))
            .collect();
        let (offer, pending) = changes.apply().context("offre vide")?;
        let conn = Self {
            rtc,
            socket,
            local,
            deadline: now,
            connected: false,
            pending: Some(pending),
            send_errors: 0,
            drop_send: 0,
            drop_recv: 0,
            rng: 1,
            dropped: 0,
        };
        Ok((conn, offer.to_sdp_string(), mids))
    }

    fn accept_answer(&mut self, sdp: &str) -> anyhow::Result<()> {
        let answer = SdpAnswer::from_sdp_string(sdp)?;
        let pending = self.pending.take().context("réponse sans offre")?;
        self.rtc.sdp_api().accept_answer(pending, answer)?;
        Ok(())
    }

    fn receive(&mut self, source: SocketAddr, data: &[u8]) {
        if self.drops(self.drop_recv) {
            return;
        }
        if let Ok(receive) = Receive::new(Protocol::Udp, source, self.local, data) {
            let _ = self
                .rtc
                .handle_input(Input::Receive(Instant::now(), receive));
        }
    }

    fn timeout(&mut self, now: Instant) {
        if self.deadline <= now {
            let _ = self.rtc.handle_input(Input::Timeout(now));
        }
    }

    fn poll(&mut self, events: &mut Vec<Event>) {
        while self.rtc.is_alive() {
            match self.rtc.poll_output() {
                Ok(Output::Timeout(deadline)) => {
                    self.deadline = deadline;
                    return;
                }
                Ok(Output::Transmit(transmit)) => {
                    if self.drops(self.drop_send) {
                        continue;
                    }
                    if self
                        .socket
                        .try_send_to(&transmit.contents, transmit.destination)
                        .is_err()
                    {
                        self.send_errors += 1;
                    }
                }
                Ok(Output::Event(event)) => {
                    if matches!(event, Event::Connected) {
                        self.connected = true;
                    }
                    events.push(event);
                }
                Err(_) => self.rtc.disconnect(),
            }
        }
    }

    fn write(&mut self, mid: Mid, rtp_time: MediaTime, payload: Vec<u8>) -> bool {
        if !self.connected {
            return false;
        }
        let Some(writer) = self.rtc.writer(mid) else {
            return false;
        };
        let Some(pt) = writer.payload_params().next().map(|params| params.pt()) else {
            return false;
        };
        writer.write(pt, Instant::now(), rtp_time, payload).is_ok()
    }
}

fn voice_config() -> RtcConfig {
    Rtc::builder().clear_codecs().enable_opus(true, false)
}

fn screen_config(reorder_video: usize) -> RtcConfig {
    let mut config = Rtc::builder()
        .clear_codecs()
        .set_reordering_size_video(reorder_video);
    config.codec_config().add_h264(
        Pt::from(H264_PT),
        Some(Pt::from(H264_RTX_PT)),
        true,
        H264_PROFILE,
    );
    config.enable_opus(true, false)
}

async fn recv_opt(
    conn: Option<&ClientConn>,
    buffer: &mut [u8],
) -> std::io::Result<(usize, SocketAddr)> {
    match conn {
        Some(conn) => conn.socket.recv_from(buffer).await,
        None => std::future::pending().await,
    }
}

async fn send_line(write: &mut OwnedWriteHalf, value: Value) -> anyhow::Result<()> {
    let mut text = value.to_string();
    text.push('\n');
    write.write_all(text.as_bytes()).await?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Charges synthétiques

/// Décalage d'horodatage RTP (vidéo 90 kHz, son 48 kHz) du partageur
/// numéro `share`, selon `variant` : la rotation 0 → 1 → 2 → 0 des
/// spectateurs donne des sauts différents, en avant, en arrière et à
/// travers le repli modulo 2^32.
fn rtp_offsets(share: usize, variant: u8) -> (u64, u64) {
    let table: [(u64, u64); 3] = match variant {
        // +3e9 (vu comme un recul modulo 2^32), -1,5e9, -1,5e9
        1 => [
            (0, 0),
            (3_000_000_000, 2_000_000_000),
            (1_500_000_000, 700_000_000),
        ],
        // +1e9 (avance), +2,5e9 (recul modulo 2^32), -3,5e9 (avance modulo 2^32)
        _ => [
            (0, 0),
            (1_000_000_000, 400_000_000),
            (3_500_000_000, 3_000_000_000),
        ],
    };
    table[share % 3]
}

fn audio_frame(sender: u64, sequence: u64, sent_us: u64, size: usize) -> Vec<u8> {
    let mut payload = Vec::with_capacity(size);
    payload.extend_from_slice(AUDIO_MAGIC);
    payload.extend_from_slice(&sender.to_be_bytes());
    payload.extend_from_slice(&sequence.to_be_bytes());
    payload.extend_from_slice(&sent_us.to_be_bytes());
    payload.resize(size.max(28), 0x5A);
    payload
}

fn read_audio(payload: &[u8]) -> Option<(u64, u64, u64)> {
    if payload.get(..4)? != AUDIO_MAGIC {
        return None;
    }
    let field = |start: usize| -> Option<u64> {
        Some(u64::from_be_bytes(
            payload.get(start..start + 8)?.try_into().ok()?,
        ))
    };
    Some((field(4)?, field(12)?, field(20)?))
}

/// Image H.264 factice en Annex B ; l'en-tête est en hexadécimal ASCII
/// pour ne jamais imiter un code de début (00 00 01).
fn video_frame(share: u64, sequence: u64, sent_us: u64, keyframe: bool, size: usize) -> Vec<u8> {
    let mut data = Vec::with_capacity(size);
    if keyframe {
        data.extend_from_slice(&[0, 0, 0, 1, 0x67, b'S', b'P', b'S', b'!']);
        data.extend_from_slice(&[0, 0, 0, 1, 0x68, b'P', b'P', b'S']);
        data.extend_from_slice(&[0, 0, 0, 1, 0x65]);
    } else {
        data.extend_from_slice(&[0, 0, 0, 1, 0x41]);
    }
    data.extend_from_slice(VIDEO_MAGIC);
    data.extend_from_slice(format!("{share:016x}|{sequence:016x}|{sent_us:016x}|").as_bytes());
    data.resize(size.max(data.len()), 0x5A);
    data
}

struct VideoHeader {
    share: u64,
    sequence: u64,
    sent_us: u64,
    keyframe: bool,
}

fn read_video(data: &[u8]) -> Option<VideoHeader> {
    let start = data.windows(4).position(|w| w == VIDEO_MAGIC)? + 4;
    let text = std::str::from_utf8(data.get(start..start + 51)?).ok()?;
    let mut fields = text.split('|');
    let mut next = || u64::from_str_radix(fields.next()?, 16).ok();
    let (share, sequence, sent_us) = (next()?, next()?, next()?);
    let keyframe = data[..start]
        .windows(4)
        .any(|w| w[..3] == [0, 0, 1] && w[3] & 0x1F == 5);
    Some(VideoHeader {
        share,
        sequence,
        sent_us,
        keyframe,
    })
}

// ---------------------------------------------------------------------------
// Comptes

#[derive(Default)]
struct AudioStats {
    frames_per_speaker: u64,
    expected: HashSet<u64>,
    warmed: HashSet<u64>,
    seen: HashMap<u64, Vec<bool>>,
    misattributed: u64,
    duplicates: u64,
    delays_us: Vec<u32>,
}

impl AudioStats {
    fn record(&mut self, payload: &[u8], now_us: u64) {
        let Some((sender, sequence, sent_us)) = read_audio(payload) else {
            self.misattributed += 1;
            return;
        };
        if !self.expected.contains(&sender) {
            self.misattributed += 1;
            return;
        }
        if sequence & WARMUP_FLAG != 0 {
            self.warmed.insert(sender);
            return;
        }
        let total = self.frames_per_speaker as usize;
        let index = sequence as usize;
        if index >= total {
            self.misattributed += 1;
            return;
        }
        let seen = self
            .seen
            .entry(sender)
            .or_insert_with(|| vec![false; total]);
        if seen[index] {
            self.duplicates += 1;
            return;
        }
        seen[index] = true;
        let delay = now_us.saturating_sub(sent_us);
        self.delays_us
            .push(u32::try_from(delay).unwrap_or(u32::MAX));
    }

    fn warm(&self) -> bool {
        self.expected.is_subset(&self.warmed)
    }
}

#[derive(Default)]
struct ViewerStats {
    target: u64,
    watch_at: Option<Instant>,
    first_frame: Option<Duration>,
    first_key: bool,
    /// Première image clé après `watch` (première image décodable).
    first_keyframe: Option<Duration>,
    switch_at: Option<Instant>,
    switch_latency: Option<Duration>,
    switch_key: bool,
    /// (partage, premier numéro, dernier numéro, trames reçues)
    segment: Option<(u64, u64, u64, u64)>,
    frames: u64,
    lost: u64,
    stale: u64,
    noncontiguous: u64,
    window_bytes: u64,
    delays_us: Vec<u32>,
    audio_frames: u64,
    audio_lost: u64,
    audio_last: Option<(u64, u64)>,
    /// Horodatage RTP de la dernière image reçue, et saut à la bascule.
    last_rtp: Option<u64>,
    switch_rtp_jump: Option<i64>,
    /// Horodatage RTP qui recule à l'intérieur d'un même partage.
    rtp_backwards: u64,
    /// Images plus courtes que prévu (incomplètes).
    truncated: u64,
    last_frame_at: Option<Instant>,
    max_gap: Duration,
    /// Délai entre la dernière image et la fin du test (reprise ou non).
    silence_at_end: Option<Duration>,
    plis_sent: u64,
    last_pli: Option<Instant>,
}

impl ViewerStats {
    fn record_video(&mut self, data: &MediaData, now_us: u64, in_window: bool, p_size: usize) {
        let Some(header) = read_video(&data.data) else {
            return;
        };
        if header.share != self.target {
            self.stale += 1;
            return;
        }
        let now = Instant::now();
        let rtp = data.time.numer();
        let expected = if header.keyframe {
            p_size * KEYFRAME_FACTOR
        } else {
            p_size
        };
        if data.data.len() * 100 < expected * 99 {
            self.truncated += 1;
        }
        if header.keyframe && self.first_keyframe.is_none() {
            self.first_keyframe = self.watch_at.map(|at| now - at);
        }
        if let Some(last) = self.last_frame_at {
            self.max_gap = self.max_gap.max(now - last);
        }
        self.last_frame_at = Some(now);
        let first_after_switch = self.switch_at.is_some() && self.switch_latency.is_none();
        if let Some(last) = self.last_rtp {
            if first_after_switch {
                self.switch_rtp_jump = Some(rtp as i64 - last as i64);
            } else if rtp < last {
                self.rtp_backwards += 1;
            }
        }
        self.last_rtp = Some(rtp);
        if first_after_switch {
            self.switch_latency = self.switch_at.map(|at| now - at);
            self.switch_key = header.keyframe;
        } else if self.first_frame.is_none() {
            self.first_frame = self.watch_at.map(|at| now - at);
            self.first_key = header.keyframe;
        }
        if !data.contiguous {
            self.noncontiguous += 1;
        }
        self.frames += 1;
        if in_window {
            self.window_bytes += data.data.len() as u64;
        }
        let delay = now_us.saturating_sub(header.sent_us);
        self.delays_us
            .push(u32::try_from(delay).unwrap_or(u32::MAX));
        self.segment = Some(match self.segment {
            Some((share, first, last, count)) if share == header.share => {
                (share, first, last.max(header.sequence), count + 1)
            }
            other => {
                self.close_segment(other);
                (header.share, header.sequence, header.sequence, 1)
            }
        });
    }

    fn close_segment(&mut self, segment: Option<(u64, u64, u64, u64)>) {
        if let Some((_, first, last, count)) = segment {
            self.lost += (last - first + 1).saturating_sub(count);
        }
    }

    fn record_audio(&mut self, payload: &[u8]) {
        let Some((sender, sequence, _)) = read_audio(payload) else {
            return;
        };
        if sender != self.target {
            return;
        }
        self.audio_frames += 1;
        if let Some((last_sender, last)) = self.audio_last
            && last_sender == sender
            && sequence > last + 1
        {
            self.audio_lost += sequence - last - 1;
        }
        self.audio_last = Some((sender, sequence));
    }
}

#[derive(Default)]
struct SdpSizes {
    voice_offer: usize,
    voice_answer: usize,
    screen_offer: usize,
    screen_answer: usize,
}

struct UserResult {
    plan: Plan,
    audio: AudioStats,
    viewer: Option<ViewerStats>,
    frames_sent: u64,
    keyframes_sent: u64,
    window_bytes_sent: u64,
    sdp: SdpSizes,
    errors: Vec<String>,
    sdp_texts: Vec<(String, String)>,
    /// Datagrammes que la socket du client n'a pas pu envoyer.
    send_errors: u64,
    /// Datagrammes jetés par la perte simulée.
    dropped: u64,
}

// ---------------------------------------------------------------------------
// Un client simulé

enum Wake {
    Voice(std::io::Result<(usize, SocketAddr)>),
    Screen(std::io::Result<(usize, SocketAddr)>),
    Line(Option<String>),
    Audio,
    Video,
    Phase(bool),
    Timer,
}

struct Client {
    plan: Plan,
    shared: Arc<Shared>,
    write: OwnedWriteHalf,
    voice: Option<ClientConn>,
    own_mid: Option<Mid>,
    screen: Option<ClientConn>,
    screen_video: Option<Mid>,
    screen_audio: Option<Mid>,
    phase: Phase,
    ready: bool,
    audio_sent: u64,
    measured: u64,
    share_audio_sent: u64,
    keyframe_wanted: bool,
    watched: bool,
    switched: bool,
    result: UserResult,
    events: Vec<Event>,
}

async fn run_user(
    plan: Plan,
    shared: Arc<Shared>,
    mut phase: watch::Receiver<Phase>,
    ready: mpsc::Sender<usize>,
) -> anyhow::Result<UserResult> {
    let args = &shared.args;
    let stream = TcpStream::connect(args.signal).await?;
    stream.set_nodelay(true)?;
    let (read, mut write) = stream.into_split();
    let (lines_tx, mut lines) = mpsc::channel(64);
    tokio::spawn(async move {
        let mut reader = BufReader::new(read).lines();
        while let Ok(Some(line)) = reader.next_line().await {
            if lines_tx.send(line).await.is_err() {
                break;
            }
        }
    });
    send_line(&mut write, json!({ "t": "hello", "user": plan.user })).await?;
    let mut sdp = SdpSizes::default();
    let (voice, own_mid) = if args.role == Role::Video {
        (None, None)
    } else {
        send_line(&mut write, json!({ "t": "join", "channel": plan.channel })).await?;
        let mut media = vec![(MediaKind::Audio, Direction::SendOnly)];
        media.extend((1..plan.members).map(|_| (MediaKind::Audio, Direction::RecvOnly)));
        let (voice, offer, mids) = ClientConn::open(voice_config(), &shared.crypto, &media).await?;
        sdp.voice_offer = offer.len();
        send_line(
            &mut write,
            json!({ "t": "offer", "session": "voice", "sdp": offer }),
        )
        .await?;
        (Some(voice), Some(mids[0]))
    };
    let audio = AudioStats {
        frames_per_speaker: args.seconds * 50,
        expected: shared
            .speakers
            .get(&plan.channel)
            .into_iter()
            .flatten()
            .copied()
            .filter(|speaker| *speaker != plan.user)
            .collect(),
        ..AudioStats::default()
    };
    let mut client = Client {
        plan,
        shared: Arc::clone(&shared),
        write,
        voice,
        own_mid,
        screen: None,
        screen_video: None,
        screen_audio: None,
        phase: Phase::Setup,
        ready: false,
        audio_sent: 0,
        measured: 0,
        share_audio_sent: 0,
        keyframe_wanted: true,
        watched: false,
        switched: false,
        result: UserResult {
            plan,
            audio,
            viewer: plan.watch.map(|_| ViewerStats::default()),
            frames_sent: 0,
            keyframes_sent: 0,
            window_bytes_sent: 0,
            sdp: SdpSizes::default(),
            errors: Vec::new(),
            sdp_texts: Vec::new(),
            send_errors: 0,
            dropped: 0,
        },
        events: Vec::new(),
    };
    if plan.share {
        send_line(&mut client.write, json!({ "t": "start_share" })).await?;
        // Quatre lignes `m=` (envoi et réception) : la session la plus
        // grosse permise, pour mesurer la taille maximale du SDP.
        let media = [
            (MediaKind::Video, Direction::SendOnly),
            (MediaKind::Audio, Direction::SendOnly),
            (MediaKind::Video, Direction::RecvOnly),
            (MediaKind::Audio, Direction::RecvOnly),
        ];
        client.open_screen(&media, &mut sdp).await?;
    }
    client.result.sdp = sdp;
    let mut voice_buffer = vec![0u8; DATAGRAM_BUFFER];
    let mut screen_buffer = vec![0u8; DATAGRAM_BUFFER];
    let mut audio_tick = tokio::time::interval(Duration::from_millis(20));
    let mut video_tick = tokio::time::interval(Duration::from_micros(1_000_000 / args.fps));
    // Un partageur en retard ne rattrape pas en rafale : comme un encodeur.
    video_tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let emits_audio = plan.speaker || plan.share;
    loop {
        client.poll_all().await?;
        if !client.ready && client.is_ready() {
            client.ready = true;
            ready.send(plan.index).await?;
        }
        let deadline = client.next_deadline();
        let wake = tokio::select! {
            received = recv_opt(client.voice.as_ref(), &mut voice_buffer) => Wake::Voice(received),
            received = recv_opt(client.screen.as_ref(), &mut screen_buffer) => Wake::Screen(received),
            line = lines.recv() => Wake::Line(line),
            _ = audio_tick.tick(), if emits_audio => Wake::Audio,
            _ = video_tick.tick(), if plan.share => Wake::Video,
            changed = phase.changed() => Wake::Phase(changed.is_ok()),
            () = tokio::time::sleep_until(deadline.into()) => Wake::Timer,
        };
        match wake {
            Wake::Voice(Ok((length, source))) => {
                if let Some(voice) = client.voice.as_mut() {
                    voice.receive(source, &voice_buffer[..length]);
                }
            }
            Wake::Screen(Ok((length, source))) => {
                if let Some(screen) = client.screen.as_mut() {
                    screen.receive(source, &screen_buffer[..length]);
                }
            }
            Wake::Voice(Err(_)) | Wake::Screen(Err(_)) => {}
            Wake::Line(Some(line)) => client.on_line(&line)?,
            Wake::Line(None) => bail!("signalisation fermée"),
            Wake::Audio => client.emit_audio(),
            Wake::Video => client.emit_video(),
            Wake::Phase(alive) => {
                if !alive {
                    bail!("orchestrateur arrêté");
                }
                client.phase = *phase.borrow_and_update();
                if matches!(client.phase, Phase::Done) {
                    break;
                }
            }
            Wake::Timer => {
                let now = Instant::now();
                if let Some(voice) = client.voice.as_mut() {
                    voice.timeout(now);
                }
                if let Some(screen) = client.screen.as_mut() {
                    screen.timeout(now);
                }
                client.scheduled_actions(now).await?;
            }
        }
    }
    if let Some(voice) = client.voice.as_mut() {
        voice.rtc.disconnect();
    }
    if let Some(screen) = client.screen.as_mut() {
        screen.rtc.disconnect();
    }
    client.result.send_errors = client.voice.as_ref().map_or(0, |v| v.send_errors)
        + client.screen.as_ref().map_or(0, |s| s.send_errors);
    client.result.dropped = client.screen.as_ref().map_or(0, |s| s.dropped);
    if let Some(viewer) = client.result.viewer.as_mut() {
        viewer.silence_at_end = viewer.last_frame_at.map(|at| at.elapsed());
        let segment = viewer.segment.take();
        viewer.close_segment(segment);
    }
    Ok(client.result)
}

impl Client {
    async fn open_screen(
        &mut self,
        media: &[(MediaKind, Direction)],
        sdp: &mut SdpSizes,
    ) -> anyhow::Result<()> {
        let (screen, offer, mids) = ClientConn::open(
            screen_config(self.shared.args.reorder_video),
            &self.shared.crypto,
            media,
        )
        .await?;
        sdp.screen_offer = offer.len();
        self.dump("offer", &offer);
        let mut screen = screen;
        let loss = self.shared.args.loss_percent;
        if self.plan.share {
            screen.simulate_loss(loss, 0.0);
        } else {
            screen.simulate_loss(0.0, loss);
        }
        self.screen = Some(screen);
        self.screen_video = Some(mids[0]);
        self.screen_audio = Some(mids[1]);
        send_line(
            &mut self.write,
            json!({ "t": "offer", "session": "screen", "sdp": offer }),
        )
        .await
    }

    fn dump(&mut self, kind: &str, sdp: &str) {
        let role = match (self.plan.share, self.plan.watch) {
            (true, _) if self.plan.index == self.shared.args.clients - 1 => "sharer",
            (false, Some(_)) if self.plan.index == 0 => "viewer",
            _ => return,
        };
        if self.shared.args.dump_sdp.is_some() {
            // Écrit après la mesure : pas d'entrée/sortie bloquante ici.
            self.result
                .sdp_texts
                .push((format!("screen-{role}-{kind}.sdp"), sdp.to_string()));
        }
    }

    fn is_ready(&self) -> bool {
        let screen_ready = !self.plan.share || self.screen.as_ref().is_some_and(|s| s.connected);
        let voice_ready = self.voice.as_ref().is_none_or(|v| v.connected);
        voice_ready && self.result.audio.warm() && screen_ready
    }

    fn next_deadline(&self) -> Instant {
        let mut deadline = Instant::now() + Duration::from_secs(1);
        if let Some(voice) = &self.voice {
            deadline = deadline.min(voice.deadline);
        }
        if let Some(screen) = &self.screen {
            deadline = deadline.min(screen.deadline);
        }
        if let Some(action) = self.next_action() {
            deadline = deadline.min(action);
        }
        deadline
    }

    fn next_action(&self) -> Option<Instant> {
        let Phase::Measure(start) = self.phase else {
            return None;
        };
        self.plan.watch?;
        let args = &self.shared.args;
        if !self.watched {
            Some(start + Duration::from_secs(args.watch_after))
        } else if !self.switched {
            Some(start + Duration::from_secs(args.seconds) / 2)
        } else {
            None
        }
    }

    async fn scheduled_actions(&mut self, now: Instant) -> anyhow::Result<()> {
        let Some(at) = self.next_action() else {
            return Ok(());
        };
        if at > now {
            return Ok(());
        }
        let Some((first, second)) = self.plan.watch else {
            return Ok(());
        };
        if !self.watched {
            self.watched = true;
            if let Some(viewer) = self.result.viewer.as_mut() {
                viewer.target = first;
                viewer.watch_at = Some(Instant::now());
            }
            send_line(&mut self.write, json!({ "t": "watch", "user": first })).await?;
            let media = [
                (MediaKind::Video, Direction::RecvOnly),
                (MediaKind::Audio, Direction::RecvOnly),
            ];
            let mut sdp = std::mem::take(&mut self.result.sdp);
            self.open_screen(&media, &mut sdp).await?;
            self.result.sdp = sdp;
        } else {
            self.switched = true;
            if let Some(viewer) = self.result.viewer.as_mut() {
                viewer.target = second;
                viewer.switch_at = Some(Instant::now());
            }
            send_line(&mut self.write, json!({ "t": "watch", "user": second })).await?;
        }
        Ok(())
    }

    fn on_line(&mut self, line: &str) -> anyhow::Result<()> {
        let message: Value = serde_json::from_str(line)?;
        match message["t"].as_str() {
            Some("answer") => {
                let sdp = message["sdp"].as_str().context("sdp")?;
                match message["session"].as_str() {
                    Some("voice") => {
                        self.result.sdp.voice_answer = sdp.len();
                        self.voice
                            .as_mut()
                            .context("réponse voix sans session")?
                            .accept_answer(sdp)?;
                    }
                    Some("screen") => {
                        self.result.sdp.screen_answer = sdp.len();
                        self.dump("answer", sdp);
                        self.screen
                            .as_mut()
                            .context("réponse écran sans session")?
                            .accept_answer(sdp)?;
                    }
                    _ => bail!("session inconnue"),
                }
            }
            Some("ok") => {}
            _ => self.result.errors.push(line.to_string()),
        }
        Ok(())
    }

    fn emit_audio(&mut self) {
        let now_us = self.shared.now_us();
        if self.plan.speaker {
            let frames = self.result.audio.frames_per_speaker;
            let sequence = match self.phase {
                Phase::Setup => Some(WARMUP_FLAG | self.audio_sent),
                Phase::Measure(_) if self.measured < frames => {
                    self.measured += 1;
                    Some(self.measured - 1)
                }
                Phase::Measure(_) | Phase::Done => None,
            };
            if let Some(sequence) = sequence {
                let size = (self.shared.args.audio_kbps * 20 / 8).max(28);
                let payload = audio_frame(self.plan.user, sequence, now_us, size);
                let time = MediaTime::new(self.audio_sent * 960, Frequency::FORTY_EIGHT_KHZ);
                self.audio_sent += 1;
                if let (Some(voice), Some(mid)) = (self.voice.as_mut(), self.own_mid) {
                    voice.write(mid, time, payload);
                }
            }
        }
        let audio_offset = self.rtp_offset().1;
        if self.plan.share
            && let (Some(screen), Some(mid)) = (self.screen.as_mut(), self.screen_audio)
        {
            let payload = audio_frame(
                self.plan.user,
                self.share_audio_sent,
                now_us,
                SHARE_AUDIO_BYTES,
            );
            let time = MediaTime::new(
                audio_offset + self.share_audio_sent * 960,
                Frequency::FORTY_EIGHT_KHZ,
            );
            if screen.write(mid, time, payload) {
                self.share_audio_sent += 1;
            }
        }
    }

    /// Décalage RTP de ce partageur (aucun sans `--rtp-skew`).
    fn rtp_offset(&self) -> (u64, u64) {
        if self.shared.args.rtp_skew == 0 {
            return (0, 0);
        }
        rtp_offsets(
            self.shared.args.clients - self.plan.user as usize,
            self.shared.args.rtp_skew,
        )
    }

    fn emit_video(&mut self) {
        let offset = self.rtp_offset().0;
        let (Some(screen), Some(mid)) = (self.screen.as_mut(), self.screen_video) else {
            return;
        };
        let args = &self.shared.args;
        let size = args.video_kbps * 1000 / 8 / args.fps as usize;
        let keyframe = self.keyframe_wanted;
        let size = if keyframe {
            size * KEYFRAME_FACTOR
        } else {
            size
        };
        let sequence = self.result.frames_sent;
        let payload = video_frame(
            self.plan.user,
            sequence,
            self.shared.now_us(),
            keyframe,
            size,
        );
        let time = MediaTime::new(
            offset + sequence * (90_000 / args.fps),
            Frequency::NINETY_KHZ,
        );
        if screen.write(mid, time, payload) {
            self.keyframe_wanted = false;
            self.result.frames_sent += 1;
            if keyframe {
                self.result.keyframes_sent += 1;
            }
            if self.in_window() {
                self.result.window_bytes_sent += size as u64;
            }
        }
    }

    fn in_window(&self) -> bool {
        let Phase::Measure(start) = self.phase else {
            return false;
        };
        let elapsed = start.elapsed();
        elapsed >= RATE_WINDOW_START && elapsed < Duration::from_secs(self.shared.args.seconds)
    }

    async fn poll_all(&mut self) -> anyhow::Result<()> {
        let mut events = std::mem::take(&mut self.events);
        if let Some(voice) = self.voice.as_mut() {
            voice.poll(&mut events);
        }
        let now_us = self.shared.now_us();
        for event in events.drain(..) {
            if let Event::MediaData(data) = event
                && Some(data.mid) != self.own_mid
            {
                self.result.audio.record(&data.data, now_us);
            }
        }
        if let Some(screen) = self.screen.as_mut() {
            screen.poll(&mut events);
        }
        let in_window = self.in_window();
        let args = &self.shared.args;
        let p_size = args.video_kbps * 1000 / 8 / args.fps as usize;
        let mut ask_keyframe = false;
        for event in events.drain(..) {
            match event {
                Event::KeyframeRequest(request) if Some(request.mid) == self.screen_video => {
                    self.keyframe_wanted = true;
                }
                Event::MediaData(data) => {
                    let Some(viewer) = self.result.viewer.as_mut() else {
                        continue;
                    };
                    if Some(data.mid) == self.screen_video {
                        viewer.record_video(&data, now_us, in_window, p_size);
                        // Comme un vrai décodeur : image clé demandée après un
                        // trou, au plus une fois par 500 ms.
                        let now = Instant::now();
                        if !data.contiguous
                            && viewer
                                .last_pli
                                .is_none_or(|at| now - at >= Duration::from_millis(500))
                        {
                            viewer.last_pli = Some(now);
                            viewer.plis_sent += 1;
                            ask_keyframe = true;
                        }
                    } else if Some(data.mid) == self.screen_audio {
                        viewer.record_audio(&data.data);
                    }
                }
                _ => {}
            }
        }
        if ask_keyframe
            && let (Some(screen), Some(mid)) = (self.screen.as_mut(), self.screen_video)
            && let Some(mut writer) = screen.rtc.writer(mid)
        {
            let _ = writer.request_keyframe(None, str0m::media::KeyframeRequestKind::Pli);
        }
        self.events = events;
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// Mémoire du serveur

struct MemoryWatch {
    stop: std_mpsc::Sender<Option<()>>,
    thread: std::thread::JoinHandle<MemoryReading>,
}

#[derive(Debug, Default)]
struct MemoryReading {
    samples: usize,
    first_kib: Option<u64>,
    peak_kib: u64,
    at_measure_kib: Option<u64>,
    peak_measure_kib: u64,
    last_kib: u64,
    cpu_at_measure: Option<String>,
    cpu_last: String,
}

impl MemoryWatch {
    fn start(pid: u32) -> Self {
        let (stop, stopped) = std_mpsc::channel();
        let thread = std::thread::spawn(move || {
            let mut reading = MemoryReading::default();
            let mut measuring = false;
            loop {
                if let Some((kib, cpu)) = ps(pid) {
                    reading.samples += 1;
                    reading.first_kib.get_or_insert(kib);
                    reading.peak_kib = reading.peak_kib.max(kib);
                    reading.last_kib = kib;
                    if measuring {
                        reading.peak_measure_kib = reading.peak_measure_kib.max(kib);
                        if reading.at_measure_kib.is_none() {
                            reading.at_measure_kib = Some(kib);
                            reading.cpu_at_measure = Some(cpu.clone());
                        }
                    }
                    reading.cpu_last = cpu;
                }
                match stopped.recv_timeout(Duration::from_millis(200)) {
                    Ok(Some(())) => measuring = true,
                    Ok(None) | Err(std_mpsc::RecvTimeoutError::Disconnected) => break,
                    Err(std_mpsc::RecvTimeoutError::Timeout) => {}
                }
            }
            reading
        });
        Self { stop, thread }
    }

    /// Début de la mesure.
    fn mark(&self) {
        let _ = self.stop.send(Some(()));
    }

    fn finish(self) -> MemoryReading {
        let _ = self.stop.send(None);
        self.thread.join().unwrap_or_default()
    }
}

fn ps(pid: u32) -> Option<(u64, String)> {
    let output = Command::new("ps")
        .args(["-o", "rss=,time=", "-p", &pid.to_string()])
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&output.stdout);
    let mut fields = text.split_whitespace();
    let kib = fields.next()?.parse().ok()?;
    Some((kib, fields.next()?.to_string()))
}

// ---------------------------------------------------------------------------
// Rapport

fn percentile(sorted: &[u32], p: f64) -> u32 {
    if sorted.is_empty() {
        return 0;
    }
    let rank = ((sorted.len() as f64) * p).ceil() as usize;
    sorted[rank.clamp(1, sorted.len()) - 1]
}

fn ms(us: u32) -> f64 {
    f64::from(us) / 1000.0
}

fn durations_line(label: &str, values: &[Duration], keys: usize) {
    let mut sorted: Vec<u32> = values
        .iter()
        .map(|d| u32::try_from(d.as_micros()).unwrap_or(u32::MAX))
        .collect();
    sorted.sort_unstable();
    println!(
        "{label} : n={} min={:.1} ms médiane={:.1} ms p95={:.1} ms max={:.1} ms ; commençant par une image clé : {keys}/{}",
        sorted.len(),
        ms(sorted.first().copied().unwrap_or(0)),
        ms(percentile(&sorted, 0.5)),
        ms(percentile(&sorted, 0.95)),
        ms(sorted.last().copied().unwrap_or(0)),
        sorted.len(),
    );
}

fn print_report(
    args: &Args,
    results: &[UserResult],
    server: &Value,
    memory: Option<&MemoryReading>,
    elapsed: Duration,
) {
    if args.role != Role::Video {
        print_audio(args, results);
    }
    println!("=== Serveur (rapport interne) ===");
    println!("{server}");
    if args.shares > 0 && args.role != Role::Audio {
        print_video(args, results);
    }
    print_sdp(args, results);
    print_memory(memory, elapsed);
}

fn print_audio(args: &Args, results: &[UserResult]) {
    println!(
        "=== Audio : {} clients, {} canaux, {} locuteurs par canal, {} kbit/s, {} s ===",
        args.clients, args.channels, args.speakers_per_channel, args.audio_kbps, args.seconds
    );
    let (mut expected, mut received, mut misattributed, mut duplicates) = (0, 0, 0, 0);
    let mut delays = Vec::new();
    for result in results {
        let audio = &result.audio;
        expected += audio.frames_per_speaker * audio.expected.len() as u64;
        received += audio.delays_us.len() as u64;
        misattributed += audio.misattributed;
        duplicates += audio.duplicates;
        delays.extend_from_slice(&audio.delays_us);
    }
    delays.sort_unstable();
    let lost = expected.saturating_sub(received);
    println!(
        "trames attendues={expected} reçues={received} perdues={lost} ({:.4} %) mal_attribuées={misattributed} doublons={duplicates}",
        lost as f64 * 100.0 / expected.max(1) as f64
    );
    println!(
        "délai de relais audio (client → client) : médiane={:.2} ms p95={:.2} ms p99={:.2} ms max={:.2} ms",
        ms(percentile(&delays, 0.5)),
        ms(percentile(&delays, 0.95)),
        ms(percentile(&delays, 0.99)),
        ms(delays.last().copied().unwrap_or(0)),
    );
}

fn print_sdp(args: &Args, results: &[UserResult]) {
    println!("=== SDP (octets) ===");
    let sizes = |pick: &dyn Fn(&UserResult) -> usize, filter: &dyn Fn(&UserResult) -> bool| {
        let values: Vec<usize> = results.iter().filter(|r| filter(r)).map(pick).collect();
        format!(
            "min={} max={}",
            values.iter().min().copied().unwrap_or(0),
            values.iter().max().copied().unwrap_or(0)
        )
    };
    let all = |_: &UserResult| true;
    let sharers = |r: &UserResult| r.plan.share;
    let viewers = |r: &UserResult| r.plan.watch.is_some();
    if args.role != Role::Video {
        println!("voix, offre : {}", sizes(&|r| r.sdp.voice_offer, &all));
        println!("voix, réponse : {}", sizes(&|r| r.sdp.voice_answer, &all));
    }
    if args.shares > 0 && args.role != Role::Audio {
        println!(
            "écran partageur, offre : {}",
            sizes(&|r| r.sdp.screen_offer, &sharers)
        );
        println!(
            "écran partageur, réponse : {}",
            sizes(&|r| r.sdp.screen_answer, &sharers)
        );
        println!(
            "écran spectateur, offre : {}",
            sizes(&|r| r.sdp.screen_offer, &viewers)
        );
        println!(
            "écran spectateur, réponse : {}",
            sizes(&|r| r.sdp.screen_answer, &viewers)
        );
    }
    let errors: Vec<&String> = results.iter().flat_map(|r| &r.errors).collect();
    let send_errors: u64 = results.iter().map(|r| r.send_errors).sum();
    println!("datagrammes non envoyés par les sockets des clients : {send_errors}");
    println!(
        "erreurs de signalisation : {} {:?}",
        errors.len(),
        errors.iter().take(5).collect::<Vec<_>>()
    );
}

fn print_memory(memory: Option<&MemoryReading>, elapsed: Duration) {
    println!("=== Mémoire du serveur (ps, toutes les 200 ms) ===");
    match memory {
        Some(m) => println!(
            "relevés={} début={} Kio pic={} Kio ({:.1} Mio) au_début_de_la_mesure={:?} Kio pic_pendant_la_mesure={} Kio ({:.1} Mio) fin={} Kio ; temps CPU au début de la mesure={:?} fin={} (durée {:.1} s)",
            m.samples,
            m.first_kib.unwrap_or(0),
            m.peak_kib,
            m.peak_kib as f64 / 1024.0,
            m.at_measure_kib,
            m.peak_measure_kib,
            m.peak_measure_kib as f64 / 1024.0,
            m.last_kib,
            m.cpu_at_measure,
            m.cpu_last,
            elapsed.as_secs_f64(),
        ),
        None => println!("non mesurée (--server-pid absent)"),
    }
}

fn print_video(args: &Args, results: &[UserResult]) {
    println!(
        "=== Vidéo : {} partages à {} kbit/s, {} images/s, {} spectateurs par partage ===",
        args.shares, args.video_kbps, args.fps, args.viewers_per_share
    );
    let viewers: Vec<&ViewerStats> = results.iter().filter_map(|r| r.viewer.as_ref()).collect();
    let firsts: Vec<Duration> = viewers.iter().filter_map(|v| v.first_frame).collect();
    let first_keys = viewers
        .iter()
        .filter(|v| v.first_frame.is_some() && v.first_key)
        .count();
    durations_line(
        "première image après watch (session écran ouverte à ce moment)",
        &firsts,
        first_keys,
    );
    println!(
        "spectateurs sans première image : {}",
        viewers.len() - firsts.len()
    );
    let first_keys: Vec<Duration> = viewers.iter().filter_map(|v| v.first_keyframe).collect();
    durations_line(
        "première image clé après watch",
        &first_keys,
        first_keys.len(),
    );
    let switches: Vec<Duration> = viewers.iter().filter_map(|v| v.switch_latency).collect();
    let switch_keys = viewers
        .iter()
        .filter(|v| v.switch_latency.is_some() && v.switch_key)
        .count();
    durations_line(
        "bascule vers un autre partage (sans renégociation)",
        &switches,
        switch_keys,
    );
    println!(
        "options : rtp_skew={} loss_percent={} reorder_video={}",
        args.rtp_skew, args.loss_percent, args.reorder_video
    );
    let mut jumps: Vec<i64> = viewers.iter().filter_map(|v| v.switch_rtp_jump).collect();
    jumps.sort_unstable();
    jumps.dedup();
    println!(
        "saut d'horodatage RTP vu par le spectateur à la bascule (valeurs distinctes) : {jumps:?}"
    );
    let backwards: u64 = viewers.iter().map(|v| v.rtp_backwards).sum();
    let truncated: u64 = viewers.iter().map(|v| v.truncated).sum();
    println!("horodatage qui recule hors bascule : {backwards} ; images incomplètes : {truncated}");
    let mut gaps: Vec<u32> = viewers
        .iter()
        .map(|v| u32::try_from(v.max_gap.as_micros()).unwrap_or(u32::MAX))
        .collect();
    gaps.sort_unstable();
    let mut silences: Vec<u32> = viewers
        .iter()
        .map(|v| {
            v.silence_at_end.map_or(u32::MAX, |d| {
                u32::try_from(d.as_micros()).unwrap_or(u32::MAX)
            })
        })
        .collect();
    silences.sort_unstable();
    println!(
        "plus long trou entre deux images par spectateur : médiane={:.1} ms p95={:.1} ms max={:.1} ms ; silence avant la fin du test : max={:.1} ms",
        ms(percentile(&gaps, 0.5)),
        ms(percentile(&gaps, 0.95)),
        ms(gaps.last().copied().unwrap_or(0)),
        ms(silences.last().copied().unwrap_or(0)),
    );
    let plis: u64 = viewers.iter().map(|v| v.plis_sent).sum();
    let dropped_send: u64 = results
        .iter()
        .filter(|r| r.plan.share)
        .map(|r| r.dropped)
        .sum();
    let dropped_recv: u64 = results
        .iter()
        .filter(|r| r.plan.watch.is_some())
        .map(|r| r.dropped)
        .sum();
    let sent: u64 = results
        .iter()
        .filter(|r| r.plan.share)
        .map(|r| r.frames_sent)
        .sum();
    println!(
        "PLI envoyés par les spectateurs={plis} ; datagrammes jetés : émission des partageurs={dropped_send} réception des spectateurs={dropped_recv} ; images envoyées par les partageurs={sent}"
    );
    let frames: u64 = viewers.iter().map(|v| v.frames).sum();
    let lost: u64 = viewers.iter().map(|v| v.lost).sum();
    let stale: u64 = viewers.iter().map(|v| v.stale).sum();
    let noncontiguous: u64 = viewers.iter().map(|v| v.noncontiguous).sum();
    println!(
        "images reçues={frames} perdues(trous)={lost} ({:.4} %) non_contiguës={noncontiguous} de l'ancien partage après bascule={stale}",
        lost as f64 * 100.0 / (frames + lost).max(1) as f64
    );
    let mut delays: Vec<u32> = viewers
        .iter()
        .flat_map(|v| v.delays_us.iter().copied())
        .collect();
    delays.sort_unstable();
    println!(
        "délai vidéo (partageur → spectateur, image complète) : médiane={:.2} ms p95={:.2} ms p99={:.2} ms max={:.2} ms",
        ms(percentile(&delays, 0.5)),
        ms(percentile(&delays, 0.95)),
        ms(percentile(&delays, 0.99)),
        ms(delays.last().copied().unwrap_or(0)),
    );
    let window = (args.seconds as f64 - RATE_WINDOW_START.as_secs_f64()).max(1.0);
    for result in results.iter().filter(|r| r.plan.share) {
        println!(
            "partage {} : images envoyées={} dont images clés={} ; débit utile envoyé dans la fenêtre={:.2} Mbit/s",
            result.plan.user,
            result.frames_sent,
            result.keyframes_sent,
            result.window_bytes_sent as f64 * 8.0 / window / 1e6,
        );
    }
    let received: u64 = viewers.iter().map(|v| v.window_bytes).sum();
    println!(
        "débit utile relayé vers les spectateurs (fenêtre {:.0}–{} s) : total={:.1} Mbit/s, moyenne par spectateur={:.2} Mbit/s",
        RATE_WINDOW_START.as_secs_f64(),
        args.seconds,
        received as f64 * 8.0 / window / 1e6,
        received as f64 * 8.0 / window / 1e6 / viewers.len().max(1) as f64,
    );
    let audio_frames: u64 = viewers.iter().map(|v| v.audio_frames).sum();
    let audio_lost: u64 = viewers.iter().map(|v| v.audio_lost).sum();
    println!("son des partages : trames reçues={audio_frames} perdues(trous)={audio_lost}");
}
