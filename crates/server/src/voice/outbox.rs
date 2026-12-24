//! Datagrams of a task on their way to the UDP port shared by all: those
//! the system refuses for lack of room are kept, in order, until the socket
//! is free again. Each task has its own queue: the voice never waits behind
//! the pictures, only behind what is already in the socket.

use std::collections::VecDeque;
use std::io::ErrorKind;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};

use tokio::net::UdpSocket;

/// Age beyond which a waiting datagram is dropped: later, live media is
/// worth nothing. It also bounds the memory of the queue.
const MAX_AGE: Duration = Duration::from_millis(250);

/// A refused datagram.
#[derive(Debug)]
struct Waiting {
    since: Instant,
    destination: SocketAddr,
    data: Vec<u8>,
}

/// Sending side of a task.
#[derive(Debug)]
pub(crate) struct Outbox {
    socket: Arc<UdpSocket>,
    waiting: VecDeque<Waiting>,
}

impl Outbox {
    /// Nothing waiting.
    pub(crate) fn new(socket: Arc<UdpSocket>) -> Self {
        Self {
            socket,
            waiting: VecDeque::new(),
        }
    }

    /// Sends the datagram now, or keeps it behind those already waiting.
    pub(crate) fn send(
        &mut self,
        destination: SocketAddr,
        data: impl Into<Vec<u8>> + AsRef<[u8]>,
        now: Instant,
    ) {
        if self.waiting.is_empty() && self.goes_out(destination, data.as_ref()) {
            return;
        }
        self.waiting.push_back(Waiting {
            since: now,
            destination,
            data: data.into(),
        });
        self.drop_late(now);
    }

    /// Is nothing waiting?
    pub(crate) fn is_empty(&self) -> bool {
        self.waiting.is_empty()
    }

    /// Waits until the socket has room.
    pub(crate) async fn writable(&self) {
        // The only failure is the end of the runtime: the server is stopping.
        let _ = self.socket.writable().await;
    }

    /// The socket has room again: sends what waits, as far as it goes.
    pub(crate) fn drain(&mut self, now: Instant) {
        self.drop_late(now);
        while let Some(next) = self.waiting.front() {
            if !self.goes_out(next.destination, &next.data) {
                return;
            }
            self.waiting.pop_front();
        }
    }

    /// `false` if the socket has no room. Any other failure loses the
    /// datagram, as the network would.
    fn goes_out(&self, destination: SocketAddr, data: &[u8]) -> bool {
        match self.socket.try_send_to(data, destination) {
            Ok(_) => true,
            Err(error) => error.kind() != ErrorKind::WouldBlock,
        }
    }

    fn drop_late(&mut self, now: Instant) {
        let late = self
            .waiting
            .iter()
            .take_while(|waiting| now.saturating_duration_since(waiting.since) > MAX_AGE)
            .count();
        if late > 0 {
            self.waiting.drain(..late);
            tracing::debug!("{late} datagrams dropped: the socket stayed full");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Outbox towards `receiver`, with this datagram already refused at
    /// `since`.
    fn refused(outbox: &mut Outbox, receiver: &UdpSocket, data: &[u8], since: Instant) {
        outbox.waiting.push_back(Waiting {
            since,
            destination: receiver.local_addr().unwrap(),
            data: data.to_vec(),
        });
    }

    async fn pair() -> (Outbox, UdpSocket) {
        let socket = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let receiver = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        (Outbox::new(Arc::new(socket)), receiver)
    }

    async fn received(receiver: &UdpSocket) -> Vec<u8> {
        let mut buffer = [0; 64];
        let length = receiver.recv(&mut buffer).await.unwrap();
        buffer[..length].to_vec()
    }

    #[tokio::test]
    async fn refused_datagrams_leave_in_order_once_there_is_room() {
        let (mut outbox, receiver) = pair().await;
        let now = Instant::now();
        refused(&mut outbox, &receiver, b"one", now);
        refused(&mut outbox, &receiver, b"two", now);
        // A new one does not overtake them.
        let destination = receiver.local_addr().unwrap();
        outbox.send(destination, b"three".to_vec(), now);
        assert_eq!(outbox.waiting.len(), 3);
        outbox.writable().await;
        outbox.drain(now);
        assert!(outbox.is_empty());
        for expected in [&b"one"[..], b"two", b"three"] {
            assert_eq!(received(&receiver).await, expected);
        }
        // Nothing waits: sent at once.
        outbox.send(destination, b"four".to_vec(), now);
        assert!(outbox.is_empty());
        assert_eq!(received(&receiver).await, b"four");
    }

    #[tokio::test]
    async fn late_datagrams_are_dropped() {
        let (mut outbox, receiver) = pair().await;
        let start = Instant::now();
        refused(&mut outbox, &receiver, b"late", start);
        let later = start + Duration::from_millis(200);
        refused(&mut outbox, &receiver, b"in time", later);
        outbox.writable().await;
        outbox.drain(start + MAX_AGE + Duration::from_millis(1));
        assert!(outbox.is_empty());
        assert_eq!(received(&receiver).await, b"in time");
    }
}
