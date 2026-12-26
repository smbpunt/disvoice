//! F08: a connection cut without being closed, against a real server
//! behind a relay that goes mute. The time is simulated; the bytes go
//! through real sockets, so each step waits for them, never for a delay.

use std::net::SocketAddr;
use std::time::Duration;

use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::watch;
use tokio::time::{Instant, advance};

use super::{alice, request, server, synchronized};
use crate::servers::{ConnectionStatus, ServerEventKind, ServerManager};

const SECOND: Duration = Duration::from_secs(1);

/// From one ping to the next; the timers round up to the millisecond.
const PING: Duration = Duration::from_millis(10_005);

/// Relay of one connection: mute, it holds the bytes of the server and
/// keeps the connection open.
struct Relay {
    port: u16,
    mute: watch::Sender<bool>,
    /// Pieces of the server that reached the relay.
    arrived: watch::Receiver<u64>,
    /// Those handed to the client.
    handed: watch::Receiver<u64>,
}

impl Relay {
    async fn start(server: SocketAddr) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let (mute, muted) = watch::channel(false);
        let (reach, arrived) = watch::channel(0);
        let (count, handed) = watch::channel(0);
        tokio::spawn(async move {
            let (client, _) = listener.accept().await.unwrap();
            let upstream = TcpStream::connect(server).await.unwrap();
            let (mut from_client, to_client) = client.into_split();
            let (from_server, mut to_server) = upstream.into_split();
            let down = hand(from_server, to_client, muted, (reach, count));
            let up = tokio::io::copy(&mut from_client, &mut to_server);
            tokio::select! { _ = down => {}, _ = up => {} }
        });
        Self {
            port,
            mute,
            arrived,
            handed,
        }
    }

    /// Waits for the server to have sent something since `before`.
    async fn hands_more_than(&mut self, before: u64) {
        self.handed.wait_for(|count| *count > before).await.unwrap();
    }
}

async fn hand(
    mut from: tokio::net::tcp::OwnedReadHalf,
    mut to: tokio::net::tcp::OwnedWriteHalf,
    mut mute: watch::Receiver<bool>,
    (reach, count): (watch::Sender<u64>, watch::Sender<u64>),
) {
    let mut bytes = vec![0; 64 * 1024];
    while let Ok(read @ 1..) = from.read(&mut bytes).await {
        reach.send_modify(|count| *count += 1);
        mute.wait_for(|mute| !*mute).await.unwrap();
        to.write_all(&bytes[..read]).await.unwrap();
        count.send_modify(|count| *count += 1);
    }
}

/// Freezes the time: it only moves by `advance`, never by itself while the
/// sockets are waited for (a blocking task running holds it).
fn frozen() -> std::sync::mpsc::Sender<()> {
    tokio::time::pause();
    let (held, wait) = std::sync::mpsc::channel::<()>();
    tokio::task::spawn_blocking(move || {
        let _ = wait.recv();
    });
    held
}

/// Lets the tasks do what the time that passed asks for.
async fn settle() {
    for _ in 0..50 {
        tokio::task::yield_now().await;
    }
}

/// Is the connection cut, by what the manager has already said?
fn cut(manager: &mut ServerManager) -> bool {
    use futures_util::FutureExt as _;
    while let Some(Some(event)) = manager.next_event().now_or_never() {
        if let ServerEventKind::Status(status) = event.kind
            && matches!(status, ConnectionStatus::Reconnecting { .. })
        {
            return true;
        }
    }
    false
}

/// Steps of a quarter of a second until the cut; the time it took.
async fn seconds_to_the_cut(manager: &mut ServerManager) -> u64 {
    let start = Instant::now();
    while !cut(manager) {
        assert!(start.elapsed() < SECOND * 40, "never cut");
        advance(SECOND / 4).await;
        settle().await;
    }
    start.elapsed().as_secs()
}

#[tokio::test]
async fn a_mute_connection_is_cut_in_10_to_20_seconds() {
    let data = tempfile::tempdir().unwrap();
    let server = server(&data).await;
    let mut relay = Relay::start(server.local_addr()).await;
    let (mut manager, _dir) = alice();
    manager.add_server(request(relay.port)).unwrap();
    synchronized(&mut manager).await;
    let held = frozen();
    for _ in 0..12 {
        let before = *relay.handed.borrow_and_update();
        advance(PING).await;
        relay.hands_more_than(before).await;
        assert!(!cut(&mut manager));
    }
    relay.mute.send_replace(true);
    let took = seconds_to_the_cut(&mut manager).await;
    assert!((10..=20).contains(&took), "{took} s");
    drop(held);
}

/// The pong reaches the computer at the very end of the delay, while the
/// connection wakes up for it: it is read before anything is judged.
#[tokio::test]
async fn a_frame_not_read_yet_counts() {
    let data = tempfile::tempdir().unwrap();
    let server = server(&data).await;
    let mut relay = Relay::start(server.local_addr()).await;
    let (mut manager, _dir) = alice();
    manager.add_server(request(relay.port)).unwrap();
    synchronized(&mut manager).await;
    let held = frozen();
    relay.mute.send_replace(true);
    let before = *relay.arrived.borrow_and_update();
    advance(PING).await;
    let mut arrived = relay.arrived.clone();
    arrived.wait_for(|count| *count > before).await.unwrap();
    settle().await;
    relay.mute.send_replace(false);
    advance(PING).await;
    settle().await;
    assert!(!cut(&mut manager));
    drop(held);
}

/// The computer sleeps for an hour: the first frame after it is enough.
#[tokio::test]
async fn waking_up_only_cuts_a_connection_that_stays_mute() {
    let data = tempfile::tempdir().unwrap();
    let server = server(&data).await;
    let mut relay = Relay::start(server.local_addr()).await;
    let (mut manager, _dir) = alice();
    manager.add_server(request(relay.port)).unwrap();
    synchronized(&mut manager).await;
    let held = frozen();
    // Asleep while a ping waits for its answer, which comes at the wake.
    relay.mute.send_replace(true);
    advance(PING).await;
    settle().await;
    advance(SECOND * 3600).await;
    settle().await;
    assert!(!cut(&mut manager), "no judgement on waking");
    let before = *relay.handed.borrow_and_update();
    relay.mute.send_replace(false);
    relay.hands_more_than(before).await;
    advance(SECOND * 9).await;
    settle().await;
    assert!(!cut(&mut manager), "the server answered");
    // The same sleep, and nothing any more.
    relay.mute.send_replace(true);
    advance(SECOND * 3600).await;
    settle().await;
    assert!(!cut(&mut manager), "no judgement on waking");
    let took = seconds_to_the_cut(&mut manager).await;
    assert!(took <= 20, "{took} s");
    drop(held);
}
