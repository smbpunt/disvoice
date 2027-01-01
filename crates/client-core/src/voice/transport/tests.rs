//! The voice session against a str0m `Rtc` in the role of the server, both
//! moved forward by hand.

use disvoice_protocol::UserId;
use str0m::change::{SdpAnswer, SdpOffer};
use str0m::media::Pt;

use super::*;

/// Maximum wait, wide for a loaded machine.
const WAIT: Duration = Duration::from_secs(30);

/// What the network does to a datagram of the server.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fate {
    Arrives,
    Lost,
    /// Comes after the next one that arrives.
    Late,
}

/// Server side of a session.
struct Relay {
    rtc: Rtc,
    socket: UdpSocket,
    late: Vec<(SocketAddr, Vec<u8>)>,
}

impl Relay {
    async fn new() -> Self {
        let mut rtc = Rtc::builder()
            .set_crypto_provider(Arc::new(str0m::crypto::from_feature_flags()))
            .set_ice_lite(true)
            .clear_codecs()
            .enable_opus(true, false)
            .build(Instant::now());
        let socket = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let local = socket.local_addr().unwrap();
        rtc.add_local_candidate(Candidate::host(local, "udp").unwrap());
        Self {
            rtc,
            socket,
            late: Vec::new(),
        }
    }

    fn answer(&mut self, offer: &str) -> String {
        let offer = SdpOffer::from_sdp_string(offer).unwrap();
        let answer = self.rtc.sdp_api().accept_offer(offer).unwrap();
        answer.to_sdp_string()
    }

    /// Offer that adds an audio track.
    fn offer_track(&mut self) -> (String, SdpPendingOffer, Mid) {
        let mut changes = self.rtc.sdp_api();
        let mid = changes.add_media(MediaKind::Audio, Direction::SendOnly, None, None, None);
        let (offer, pending) = changes.apply().unwrap();
        (offer.to_sdp_string(), pending, mid)
    }

    fn write(&mut self, mid: Mid, index: u64) {
        let writer = self.rtc.writer(mid).unwrap();
        let pt: Pt = writer.payload_params().next().unwrap().pt();
        let time = MediaTime::new(index * SAMPLES_PER_FRAME, Frequency::FORTY_EIGHT_KHZ);
        let payload = index.to_be_bytes().to_vec();
        writer.write(pt, Instant::now(), time, payload).unwrap();
    }

    fn turn(&mut self, fate: Fate) {
        let mut buffer = [0; DATAGRAM_BUFFER];
        let local = self.socket.local_addr().unwrap();
        while let Ok((length, source)) = self.socket.try_recv_from(&mut buffer) {
            let receive = Receive::new(Protocol::Udp, source, local, &buffer[..length]).unwrap();
            let input = Input::Receive(Instant::now(), receive);
            self.rtc.handle_input(input).unwrap();
        }
        let now = Input::Timeout(Instant::now());
        self.rtc.handle_input(now).unwrap();
        loop {
            match self.rtc.poll_output().unwrap() {
                Output::Timeout(_) => return,
                Output::Event(_) => {}
                Output::Transmit(transmit) => {
                    let to = transmit.destination;
                    match (is_rtp(&transmit.contents), fate) {
                        (true, Fate::Lost) => {}
                        (true, Fate::Late) => self.late.push((to, transmit.contents.to_vec())),
                        (true, Fate::Arrives) => {
                            self.socket.try_send_to(&transmit.contents, to).unwrap();
                            for (to, datagram) in self.late.drain(..) {
                                self.socket.try_send_to(&datagram, to).unwrap();
                            }
                        }
                        (false, _) => {
                            self.socket.try_send_to(&transmit.contents, to).unwrap();
                        }
                    }
                }
            }
        }
    }
}

/// RTP, neither STUN, DTLS nor RTCP (RFC 5761, RFC 7983).
fn is_rtp(datagram: &[u8]) -> bool {
    (128..192).contains(&datagram[0]) && !(192..224).contains(&datagram[1])
}

/// Client side of a session, with its own ends.
struct Client {
    transport: Transport,
    offer: String,
    frames: mpsc::Receiver<VoiceFrame>,
    connected: watch::Receiver<bool>,
}

impl Client {
    async fn new() -> Self {
        let socket = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let (frames_tx, frames) = mpsc::channel(64);
        let (connected_tx, connected) = watch::channel(false);
        let crypto = Arc::new(str0m::crypto::from_feature_flags());
        let (transport, offer) = Transport::new(crypto, socket, frames_tx, connected_tx).unwrap();
        Self {
            transport,
            offer,
            frames,
            connected,
        }
    }

    fn turn(&mut self) {
        let mut buffer = [0; DATAGRAM_BUFFER];
        while let Ok((length, source)) = self.transport.socket.try_recv_from(&mut buffer) {
            self.transport.receive(source, &buffer[..length]);
            self.transport.poll();
        }
        self.transport.handle(Input::Timeout(Instant::now()));
        self.transport.poll();
    }

    /// What was received since the last call.
    fn received(&mut self) -> Vec<VoiceFrame> {
        std::iter::from_fn(|| self.frames.try_recv().ok()).collect()
    }
}

/// Session negotiated and established.
async fn establish(client: &mut Client, relay: &mut Relay) {
    let answer = relay.answer(&client.offer.clone());
    client.transport.accept_answer(&answer).unwrap();
    let established = async {
        while !*client.connected.borrow() {
            exchange(client, relay, Fate::Arrives).await;
        }
    };
    let waited = tokio::time::timeout(WAIT, established).await;
    waited.expect("session established");
}

async fn exchange(client: &mut Client, relay: &mut Relay, fate: Fate) {
    relay.turn(fate);
    tokio::time::sleep(Duration::from_millis(5)).await;
    client.turn();
}

/// The server adds a track that carries `source`.
fn add_track(client: &mut Client, relay: &mut Relay, source: TrackSource) -> Mid {
    let (offer, pending, mid) = relay.offer_track();
    client.transport.execute(Command::Track(source, mid));
    let answer = client.transport.accept_offer(&offer).unwrap().unwrap();
    let answer = SdpAnswer::from_sdp_string(&answer).unwrap();
    let changes = relay.rtc.sdp_api();
    changes.accept_answer(pending, answer).unwrap();
    mid
}

/// Frames as they come out, by number.
fn numbers(frames: &[VoiceFrame]) -> Vec<u64> {
    let number = |frame: &VoiceFrame| match frame {
        VoiceFrame::Music(MusicFrame { rtp_time, .. })
        | VoiceFrame::Member(IncomingFrame { rtp_time, .. }) => rtp_time / SAMPLES_PER_FRAME,
    };
    frames.iter().map(number).collect()
}

/// F544: the music is told from the voices by its track, not by a member.
#[tokio::test]
async fn the_music_is_not_the_voice_of_a_member() {
    let (mut client, mut relay) = (Client::new().await, Relay::new().await);
    establish(&mut client, &mut relay).await;
    let alice = UserId::new(7).unwrap();
    let voice = add_track(
        &mut client,
        &mut relay,
        TrackSource::Member { user_id: alice },
    );
    let music = add_track(&mut client, &mut relay, TrackSource::Music);
    for (mid, index) in [(voice, 40), (music, 90)] {
        relay.write(mid, index);
        exchange(&mut client, &mut relay, Fate::Arrives).await;
    }
    let expected = [
        VoiceFrame::Member(IncomingFrame {
            user_id: alice,
            rtp_time: 40 * SAMPLES_PER_FRAME,
            payload: 40_u64.to_be_bytes().as_slice().into(),
        }),
        VoiceFrame::Music(MusicFrame {
            rtp_time: 90 * SAMPLES_PER_FRAME,
            payload: 90_u64.to_be_bytes().as_slice().into(),
        }),
    ];
    assert_eq!(client.received(), expected);
}

/// A lost frame delays none of the following ones; a late one still comes: the
/// buffers of the audio chain decide what to do with it.
#[tokio::test]
async fn a_lost_or_late_frame_holds_nothing_back() {
    let (mut client, mut relay) = (Client::new().await, Relay::new().await);
    establish(&mut client, &mut relay).await;
    let music = add_track(&mut client, &mut relay, TrackSource::Music);
    let fates = [
        Fate::Arrives,
        Fate::Lost,
        Fate::Arrives,
        Fate::Late,
        Fate::Arrives,
        Fate::Arrives,
    ];
    let mut received = Vec::new();
    for (index, fate) in (0..).zip(fates) {
        relay.write(music, index);
        exchange(&mut client, &mut relay, fate).await;
        received.push(numbers(&client.received()));
    }
    let expected: [&[u64]; 6] = [&[0], &[], &[2], &[], &[4, 3], &[5]];
    assert_eq!(received, expected);
}

/// Quick change of channel: the server had not finished with the session just
/// left. Its answer, its offer and its track reach the new session, whose own
/// offer waits; the new session connects all the same.
#[tokio::test]
async fn the_signalling_of_the_session_just_left_is_ignored() {
    let (left, mut old_relay) = (Client::new().await, Relay::new().await);
    let old_answer = old_relay.answer(&left.offer);
    let (old_offer, _, old_track) = old_relay.offer_track();

    let (mut client, mut relay) = (Client::new().await, Relay::new().await);
    let answered = client.transport.accept_answer(&old_answer);
    answered.expect("ignored, not refused");
    let old = Command::Track(TrackSource::Music, old_track);
    client.transport.execute(old);
    assert_eq!(client.transport.accept_offer(&old_offer).unwrap(), None);

    establish(&mut client, &mut relay).await;
    let music = add_track(&mut client, &mut relay, TrackSource::Music);
    relay.write(music, 3);
    exchange(&mut client, &mut relay, Fate::Arrives).await;
    assert_eq!(numbers(&client.received()), [3]);
}

/// An answer that nobody waits for is still an error.
#[tokio::test]
async fn an_answer_without_an_offer_is_refused() {
    let (mut client, mut relay) = (Client::new().await, Relay::new().await);
    let answer = relay.answer(&client.offer.clone());
    client.transport.accept_answer(&answer).unwrap();
    assert!(client.transport.accept_answer(&answer).is_err());
}

/// The slot taken stands for a request on its way while the session ends by
/// itself: the connection waits for its answer.
#[tokio::test]
async fn a_request_made_as_the_session_ends_is_let_go() {
    let socket = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let crypto = Arc::new(str0m::crypto::from_feature_flags());
    let (frames, _heard) = mpsc::channel(1);
    let (mut transport, _offer) =
        Transport::new(crypto, socket, frames, watch::Sender::new(false)).unwrap();
    transport.rtc.disconnect();
    let (commands, receiver) = mpsc::channel(1);
    let on_its_way = commands.reserve().await.unwrap();
    let session = tokio::spawn(transport.run(receiver));
    commands.closed().await;
    let (reply, answer) = oneshot::channel();
    on_its_way.send(Command::Offer(String::new(), reply));
    let answered = tokio::time::timeout(WAIT, answer).await;
    assert!(answered.expect("let go").is_err());
    session.await.unwrap();
}
