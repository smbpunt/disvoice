//! Relais UDP à pertes entre une session `screen` et le serveur : le client
//! croit joindre le serveur au port du relais (candidat réécrit dans la
//! réponse SDP), et le relais perd la part voulue des paquets qui
//! descendent vers lui.

use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use tokio::net::UdpSocket;
use tokio::sync::watch;
use tokio::task::JoinHandle;

/// Relais à pertes.
pub(super) struct LossyProxy {
    /// Adresse que voit le client.
    front: SocketAddr,
    /// Adresse UDP du serveur, lue dans sa réponse SDP.
    server: watch::Sender<Option<SocketAddr>>,
    /// Paquets perdus vers le client, pour mille.
    loss: Arc<AtomicU32>,
    /// Paquets effectivement perdus.
    dropped: Arc<AtomicU32>,
    task: JoinHandle<()>,
}

impl LossyProxy {
    /// Relais vers le serveur dont la réponse SDP passera par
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

    /// Part des paquets perdus vers le client, en pour cent.
    pub(super) fn set_loss_percent(&self, percent: u32) {
        self.loss.store(percent * 10, Ordering::Relaxed);
    }

    /// Paquets perdus jusqu'ici.
    pub(super) fn dropped(&self) -> u32 {
        self.dropped.load(Ordering::Relaxed)
    }

    /// Réponse SDP du serveur où son candidat devient le relais.
    pub(super) fn rewrite(&self, sdp: &str) -> String {
        // a=candidate:<fondation> <composant> udp <priorité> <ip> <port> typ host
        let candidate = sdp
            .lines()
            .find(|line| line.starts_with("a=candidate:"))
            .expect("candidat du serveur");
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
    // Tirage reproductible (xorshift) : le même test perd les mêmes paquets.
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
