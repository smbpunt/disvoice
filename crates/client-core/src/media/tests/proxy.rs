//! Lossy UDP relay between a `screen` session and the server: the client
//! believes it reaches the server at the relay's port (candidate rewritten in the
//! SDP answer), and the relay drops the wanted share of the packets
//! going down to it.

use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use tokio::net::UdpSocket;
use tokio::sync::watch;
use tokio::task::JoinHandle;

/// Lossy relay.
pub(super) struct LossyProxy {
    /// Address the client sees.
    front: SocketAddr,
    /// UDP address of the server, read from its SDP answer.
    server: watch::Sender<Option<SocketAddr>>,
    /// Packets lost towards the client, per thousand.
    loss: Arc<AtomicU32>,
    /// Paquets effectivement perdus.
    dropped: Arc<AtomicU32>,
    task: JoinHandle<()>,
}

impl LossyProxy {
    /// Relay towards the server whose SDP answer will go through
    /// [`Self::rewrite`].
    pub(super) async fn start() -> Self {
        let front = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let back = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let loss = Arc::new(AtomicU32::new(0));
        let address = front.local_addr().unwrap();
        let dropped = Arc::new(AtomicU32::new(0));
        let (server, target) = watch::channel(None);
        let counters = (Arc::clone(&loss), Arc::clone(&dropped));
        let task = tokio::spawn(relay(front, back, target, counters));
        Self {
            front: address,
            server,
            loss,
            dropped,
            task,
        }
    }

    /// Share of the packets lost towards the client, in percent.
    pub(super) fn set_loss_percent(&self, percent: u32) {
        self.loss.store(percent * 10, Ordering::Relaxed);
    }

    /// Paquets perdus jusqu'ici.
    pub(super) fn dropped(&self) -> u32 {
        self.dropped.load(Ordering::Relaxed)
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
        sdp.replace(&from, &to)
    }
}

impl Drop for LossyProxy {
    fn drop(&mut self) {
        self.task.abort();
    }
}

async fn relay(
    front: UdpSocket,
    back: UdpSocket,
    mut target: watch::Receiver<Option<SocketAddr>>,
    (loss, dropped): (Arc<AtomicU32>, Arc<AtomicU32>),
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
                let _ = back.send_to(&up[..length], server).await;
            }
            Ok((length, _)) = back.recv_from(&mut down) => {
                state ^= state << 13;
                state ^= state >> 17;
                state ^= state << 5;
                let lost = state % 1000 < loss.load(Ordering::Relaxed);
                if lost {
                    dropped.fetch_add(1, Ordering::Relaxed);
                }
                if let (Some(client), false) = (client, lost) {
                    let _ = front.send_to(&down[..length], client).await;
                }
            }
        }
    }
}
