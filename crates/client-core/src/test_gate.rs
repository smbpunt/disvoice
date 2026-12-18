//! Tests: TCP relay between a client and a server, that the test closes
//! and opens again. Closed, it cuts the connections going through it and
//! holds the new ones until it opens; the server and those connected
//! directly stay up.

use std::net::SocketAddr;
use std::time::Duration;

use tokio::net::{TcpListener, TcpStream};
use tokio::sync::watch;
use tokio::task::JoinHandle;

pub(crate) struct Gate {
    port: u16,
    open: watch::Sender<bool>,
    accepted: watch::Receiver<usize>,
    task: JoinHandle<()>,
}

impl Gate {
    /// Relay towards `server`, open or closed.
    pub(crate) async fn start(server: SocketAddr, open: bool) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("relay port");
        let port = listener.local_addr().expect("relay address").port();
        let (open, watched) = watch::channel(open);
        let (count, accepted) = watch::channel(0);
        let task = tokio::spawn(accept(listener, server, watched, count));
        Self {
            port,
            open,
            accepted,
            task,
        }
    }

    /// Port the client connects to.
    pub(crate) fn port(&self) -> u16 {
        self.port
    }

    /// Cuts the connections through the relay and holds the new ones.
    #[cfg_attr(
        not(feature = "share"),
        allow(dead_code, reason = "used by the engine tests")
    )]
    pub(crate) fn close(&self) {
        self.open.send_replace(false);
    }

    /// Lets the connections through again.
    pub(crate) fn open(&self) {
        self.open.send_replace(true);
    }

    /// Waits for `count` connections to have reached the relay.
    pub(crate) async fn accepted(&mut self, count: usize) {
        let reached = self.accepted.wait_for(|accepted| *accepted >= count);
        tokio::time::timeout(Duration::from_secs(30), reached)
            .await
            .expect("connection to the relay")
            .expect("relay running");
    }
}

impl Drop for Gate {
    fn drop(&mut self) {
        self.task.abort();
    }
}

async fn accept(
    listener: TcpListener,
    server: SocketAddr,
    open: watch::Receiver<bool>,
    count: watch::Sender<usize>,
) {
    while let Ok((client, _)) = listener.accept().await {
        count.send_modify(|count| *count += 1);
        tokio::spawn(relay(client, server, open.clone()));
    }
}

/// Waits for the gate to be open, then relays until one side closes or the
/// gate closes.
async fn relay(mut client: TcpStream, server: SocketAddr, mut open: watch::Receiver<bool>) {
    if open.wait_for(|open| *open).await.is_err() {
        return;
    }
    let Ok(mut upstream) = TcpStream::connect(server).await else {
        return;
    };
    tokio::select! {
        _ = tokio::io::copy_bidirectional(&mut client, &mut upstream) => {}
        _ = open.wait_for(|open| !*open) => {}
    }
}
