//! Sending on an established session, with a str0m `Rtc` in the role of the
//! server on its own socket.

use super::*;

/// Maximum wait, wide for a loaded machine.
pub(super) const WAIT: Duration = Duration::from_secs(30);

/// Server and its socket, moved forward by hand.
pub(super) struct Server {
    pub(super) rtc: Rtc,
    socket: UdpSocket,
}

impl Server {
    async fn new() -> Self {
        Self::on(server()).await
    }

    pub(super) async fn on(mut rtc: Rtc) -> Self {
        let socket = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let local = socket.local_addr().unwrap();
        rtc.add_local_candidate(Candidate::host(local, "udp").unwrap());
        Self { rtc, socket }
    }

    /// Handles what was received and sends what is due; returns the number
    /// of datagrams received.
    pub(super) fn turn(&mut self) -> usize {
        let mut buffer = [0u8; DATAGRAM_BUFFER];
        let local = self.socket.local_addr().unwrap();
        let mut received = 0;
        while let Ok((length, source)) = self.socket.try_recv_from(&mut buffer) {
            let data = &buffer[..length];
            let receive = Receive::new(Protocol::Udp, source, local, data).unwrap();
            let input = Input::Receive(Instant::now(), receive);
            self.rtc.handle_input(input).unwrap();
            received += 1;
        }
        self.rtc
            .handle_input(Input::Timeout(Instant::now()))
            .unwrap();
        loop {
            match self.rtc.poll_output().unwrap() {
                Output::Timeout(_) => return received,
                Output::Transmit(transmit) => {
                    let sent = self
                        .socket
                        .try_send_to(&transmit.contents, transmit.destination);
                    sent.unwrap();
                }
                Output::Event(_) => {}
            }
        }
    }
}

/// Client sharing on an established session.
async fn sharing(server: &mut Server) -> (Transport, Arc<SenderSignals>) {
    let mut client = client().await;
    let offer = client.want(&[SHARING]).unwrap().unwrap();
    let answer = answer(&mut server.rtc, &offer);
    client.accept_answer(&answer).unwrap();
    let full = WantedVersions::new(vec![VideoVersion::Full]).unwrap();
    let signals = Arc::new(SenderSignals::new(VideoKind::Share, &full, Arc::default()));
    client.plug_sender(VideoKind::Share, Some(Arc::clone(&signals)));
    establish(&mut client, server).await;
    (client, signals)
}

pub(super) async fn establish(client: &mut Transport, server: &mut Server) {
    let established = async {
        while !*client.connected.borrow() {
            exchange(client, server).await;
        }
    };
    tokio::time::timeout(WAIT, established)
        .await
        .expect("session established");
}

/// A little time passes on both sides.
pub(super) async fn exchange(client: &mut Transport, server: &mut Server) {
    tokio::time::sleep(Duration::from_millis(5)).await;
    client.read_waiting(&mut [0; DATAGRAM_BUFFER]);
    client.handle(Input::Timeout(Instant::now()));
    client.poll();
    server.turn();
}

/// Picture of the full version, of this size.
fn sized_picture(from: &Arc<SenderSignals>, bytes: usize, timestamp: Duration) -> Media {
    let mut data = vec![0x55; bytes];
    data[..5].copy_from_slice(&[0, 0, 0, 1, 0x65]);
    let frame = EncodedFrame::new(data, FrameKind::Key, timestamp).unwrap();
    Media {
        from: Arc::clone(from),
        content: Content::Picture(VideoVersion::Full, frame),
    }
}

/// str0m spaces the packets of a picture out by deadlines: a task that comes
/// back late catches up on all of them at once, not one per turn (T164: most
/// of the pictures were lost otherwise).
#[tokio::test]
async fn a_late_task_sends_all_the_packets_that_are_due() {
    let mut server = Server::new().await;
    let (mut client, signals) = sharing(&mut server).await;
    client.poll();
    server.turn();
    // About a hundred packets.
    client.send(sized_picture(&signals, 120_000, Duration::ZERO));
    client.handle(Input::Timeout(Instant::now()));
    client.poll();
    server.turn();
    tokio::time::sleep(Duration::from_millis(60)).await;
    client.poll();
    let sent = server.turn();
    assert!(sent > 10, "{sent} packets after 60 ms");
}
