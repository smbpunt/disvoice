//! Lossy UDP relay between a `screen` session and the server: the client
//! believes it reaches the server at the relay's port (candidate rewritten in the
//! SDP answer), and the relay drops the wanted share of the packets
//! going down to it. Through it, the client does not tell the server when each
//! packet arrives: the server would take a viewer that a loaded machine makes
//! late for one with a slow link, and cut its pictures (F487). What it does of
//! a slow link is tested on its side.

use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use disvoice_protocol::H264_RTX_PAYLOAD_TYPE;
use tokio::net::UdpSocket;
use tokio::sync::watch;
use tokio::task::JoinHandle;

/// Lossy relay.
pub(super) struct LossyProxy {
    /// Address the client sees.
    front: SocketAddr,
    /// UDP address of the server, read from its SDP answer.
    server: watch::Sender<Option<SocketAddr>>,
    counters: Arc<Counters>,
    task: JoinHandle<()>,
}

#[derive(Default)]
struct Counters {
    /// Packets to lose towards the client, per thousand.
    loss: AtomicU32,
    /// Lose every picture and sound packet towards the client.
    media_cut: AtomicBool,
    /// Packets lost.
    dropped: AtomicU32,
    /// Picture and sound packets sent by the client.
    media: AtomicU32,
}

impl LossyProxy {
    /// Relay towards the server whose SDP answer will go through
    /// [`Self::rewrite`].
    pub(super) async fn start() -> Self {
        let front = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let back = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let address = front.local_addr().unwrap();
        let (server, target) = watch::channel(None);
        let counters = Arc::new(Counters::default());
        let task = tokio::spawn(relay(front, back, target, Arc::clone(&counters)));
        Self {
            front: address,
            server,
            counters,
            task,
        }
    }

    /// Share of the packets lost towards the client, in percent.
    pub(super) fn set_loss_percent(&self, percent: u32) {
        self.counters.loss.store(percent * 10, Ordering::Relaxed);
    }

    /// Loses every picture and sound packet towards the client, the session
    /// itself staying established, or none any more.
    pub(super) fn cut_media(&self, cut: bool) {
        self.counters.media_cut.store(cut, Ordering::Relaxed);
    }

    /// Packets lost so far.
    pub(super) fn dropped(&self) -> u32 {
        self.counters.dropped.load(Ordering::Relaxed)
    }

    /// Picture and sound packets the client has sent so far.
    pub(super) fn media_sent(&self) -> u32 {
        self.counters.media.load(Ordering::Relaxed)
    }

    /// SDP answer of the server where its candidate becomes the relay.
    pub(super) fn rewrite(&self, sdp: &str) -> String {
        // a=candidate:<foundation> <component> udp <priority> <ip> <port> typ host
        let candidate = sdp
            .lines()
            .find(|line| line.starts_with("a=candidate:"))
            .expect("server candidate");
        let fields: Vec<&str> = candidate.split_whitespace().collect();
        let server: SocketAddr = format!("{}:{}", fields[4], fields[5]).parse().unwrap();
        self.server.send_replace(Some(server));
        let from = format!("{} {}", fields[4], fields[5]);
        let to = format!("{} {}", self.front.ip(), self.front.port());
        without_reports(&sdp.replace(&from, &to))
    }
}

/// SDP without the reports of arrival of the packets (transport-wide
/// congestion control).
fn without_reports(sdp: &str) -> String {
    let about = |line: &&str| line.contains("transport-wide-cc") || line.contains("transport-cc");
    assert!(sdp.lines().any(|line| about(&line)), "no reports to remove");
    let kept = sdp.lines().filter(|line| !about(line));
    kept.flat_map(|line| [line, "\r\n"]).collect()
}

impl Drop for LossyProxy {
    fn drop(&mut self) {
        self.task.abort();
    }
}

/// Picture or sound: RTP (neither RTCP, STUN nor DTLS, RFC 7983 and 5761),
/// except the retransmission stream, where str0m keeps some padding as long as
/// a video track is open.
fn is_media(packet: &[u8]) -> bool {
    let &[128..=191, kind, ..] = packet else {
        return false;
    };
    let kind = kind & 0x7f;
    !(64..96).contains(&kind) && kind != H264_RTX_PAYLOAD_TYPE
}

/// Everything a media track carries, retransmissions included.
fn is_rtp(packet: &[u8]) -> bool {
    matches!(packet, &[128..=191, kind, ..] if !(64..96).contains(&(kind & 0x7f)))
}

async fn relay(
    front: UdpSocket,
    back: UdpSocket,
    mut target: watch::Receiver<Option<SocketAddr>>,
    counters: Arc<Counters>,
) {
    let Ok(Some(server)) = target.wait_for(Option::is_some).await.map(|server| *server) else {
        return;
    };
    let mut client: Option<SocketAddr> = None;
    let (mut up, mut down) = (vec![0u8; 2048], vec![0u8; 2048]);
    // Reproducible draw (xorshift): the same test loses the same packets.
    let mut state = 0x2545_f491_u32;
    loop {
        tokio::select! {
            Ok((length, source)) = front.recv_from(&mut up) => {
                client = Some(source);
                if is_media(&up[..length]) {
                    counters.media.fetch_add(1, Ordering::Relaxed);
                }
                let _ = back.send_to(&up[..length], server).await;
            }
            Ok((length, _)) = back.recv_from(&mut down) => {
                state ^= state << 13;
                state ^= state >> 17;
                state ^= state << 5;
                let cut = counters.media_cut.load(Ordering::Relaxed) && is_rtp(&down[..length]);
                let lost = cut || state % 1000 < counters.loss.load(Ordering::Relaxed);
                if lost {
                    counters.dropped.fetch_add(1, Ordering::Relaxed);
                }
                if let (Some(client), false) = (client, lost) {
                    let _ = front.send_to(&down[..length], client).await;
                }
            }
        }
    }
}
