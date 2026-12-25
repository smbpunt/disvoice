//! What leaves a viewer's session, and when: a real client in front of it, on
//! a link whose time is simulated.

use std::collections::VecDeque;

use disvoice_protocol::{MediaId, OfferedTrack};
use str0m::media::{Direction, Frequency, MediaKind, MediaTime};
use str0m::net::{Protocol, Receive};
use str0m::{Candidate, Input, Output};

use super::*;

/// Largest payload that str0m puts in a packet, and a little less.
const PACKET_BYTES: usize = 1_100;

/// Packets of the pictures relayed, about.
const PACKETS: usize = 250;

const VIEW: TrackRole = TrackRole::View {
    slot: VideoSlot::FIRST,
};

/// Datagrams on their way and when they arrive.
type Wire = VecDeque<(Instant, Vec<u8>)>;

struct Scene {
    peer: ScreenPeer,
    client: Rtc,
    line: Mid,
    start: Instant,
    now: Instant,
    /// One way.
    delay: Duration,
    to_client: Wire,
    to_server: Wire,
    /// Packets of pictures sent, retransmissions apart, and the one to lose.
    sent: Vec<Instant>,
    lost: Option<usize>,
    /// Size of the pictures received whole.
    pictures: Vec<usize>,
}

fn address(port: u16) -> SocketAddr {
    SocketAddr::from(([127, 0, 0, 1], port))
}

/// Client that offers the view.
fn client(now: Instant) -> (Rtc, Mid, SdpOffer, str0m::change::SdpPendingOffer) {
    let mut config = Rtc::builder().clear_codecs();
    config.codec_config().add_h264(
        Pt::from(H264_PAYLOAD_TYPE),
        Some(Pt::from(H264_RTX_PAYLOAD_TYPE)),
        true,
        H264_PROFILE_LEVEL_ID,
    );
    let mut client = with_marks(config).build(now);
    client.add_local_candidate(Candidate::host(address(2), "udp").unwrap());
    let mut changes = client.sdp_api();
    let line = changes.add_media(MediaKind::Video, Direction::RecvOnly, None, None, None);
    let (offer, pending) = changes.apply().unwrap();
    (client, line, offer, pending)
}

impl Scene {
    /// Session established on a link of this delay.
    fn new(delay: Duration) -> Self {
        let now = Instant::now();
        let (mut client, line, offer, pending) = client(now);
        let text = offer.to_sdp_string();
        let crypto = Arc::new(str0m::crypto::from_feature_flags());
        let id = (SessionId(1), 1);
        let mut peer = ScreenPeer::open(&crypto, address(1), id, &text, now).unwrap();
        let track = OfferedTrack {
            mid: MediaId::new(line.to_string()).unwrap(),
            role: VIEW,
        };
        let tracks = OfferedTracks::new(vec![track]).unwrap();
        let answer = peer.accept_offer(offer, &tracks).unwrap();
        let answer = str0m::change::SdpAnswer::from_sdp_string(answer.as_str()).unwrap();
        client.sdp_api().accept_answer(pending, answer).unwrap();
        let mut scene = Self {
            peer,
            client,
            line,
            start: now,
            now,
            delay,
            to_client: Wire::new(),
            to_server: Wire::new(),
            sent: Vec::new(),
            lost: None,
            pictures: Vec::new(),
        };
        scene.run(Duration::from_secs(1));
        assert!(scene.client.is_connected());
        scene
    }

    /// Lets this time go by.
    fn run(&mut self, time: Duration) {
        let end = self.now + time;
        loop {
            let deadline = self.poll_server().min(self.poll_client());
            let arrivals = [self.to_client.front(), self.to_server.front()];
            let arrivals = arrivals.into_iter().flatten().map(|(due, _)| *due);
            let next = arrivals.fold(deadline, Instant::min);
            if next > end {
                self.now = end;
                return;
            }
            self.now = self.now.max(next);
            self.deliver();
        }
    }

    /// Hands over what has arrived, and advances both sides.
    fn deliver(&mut self) {
        let now = self.now;
        while let Some((_, data)) = self.to_client.pop_front_if(|(due, _)| *due <= now) {
            let receive = Receive::new(Protocol::Udp, address(1), address(2), &data).unwrap();
            let input = Input::Receive(now, receive);
            self.client.handle_input(input).unwrap();
        }
        while let Some((_, data)) = self.to_server.pop_front_if(|(due, _)| *due <= now) {
            self.peer.link().receive(now, address(2), &data);
        }
        self.client.handle_input(Input::Timeout(now)).unwrap();
        self.peer.link().timeout(now);
    }

    fn poll_server(&mut self) -> Instant {
        loop {
            match self.peer.link().rtc().poll_output().unwrap() {
                Output::Timeout(deadline) => return deadline,
                Output::Transmit(transmit) => {
                    let data = transmit.contents.to_vec();
                    let picture = matches!(data[..], [128..=191, kind, ..]
                        if kind & 0x7F == H264_PAYLOAD_TYPE);
                    if picture {
                        self.sent.push(self.now);
                    }
                    if !picture || self.lost != Some(self.sent.len()) {
                        self.to_client.push_back((self.now + self.delay, data));
                    }
                }
                Output::Event(_) => {}
            }
        }
    }

    fn poll_client(&mut self) -> Instant {
        loop {
            match self.client.poll_output().unwrap() {
                Output::Timeout(deadline) => return deadline,
                Output::Transmit(transmit) => {
                    let data = transmit.contents.to_vec();
                    self.to_server.push_back((self.now + self.delay, data));
                }
                Output::Event(Event::MediaData(data)) => self.pictures.push(data.data.len()),
                Output::Event(_) => {}
            }
        }
    }

    /// The server relays a key frame of [`PACKETS`].
    fn relay(&mut self) {
        let mut picture = vec![0, 0, 0, 1, 0x65];
        picture.resize(PACKETS * PACKET_BYTES, 0x5A);
        let writer = self.peer.link().rtc().writer(self.line).unwrap();
        let pt = writer.payload_params().next().unwrap().pt();
        let elapsed = (self.now - self.start).as_millis();
        let time = MediaTime::new(u64::try_from(elapsed).unwrap() * 90, Frequency::NINETY_KHZ);
        writer.write(pt, self.now, time, picture).unwrap();
        self.peer.link().timeout(self.now);
    }
}

/// F487: a key frame of far more than 100 packets leaves spread out, here at
/// about 12 Mbit/s: the client has time to ask again for the one that is lost,
/// wherever it is, and receives the picture whole without another key frame.
/// Sent at once, it might never ask: str0m only follows the last 100 packets,
/// and asks every 33 ms. Beyond 20 Mbit/s, it still happens.
#[test]
fn a_lost_packet_of_a_large_key_frame_is_repaired() {
    let mut scene = Scene::new(Duration::from_millis(50));
    let desired = Desired {
        asked: 5_000,
        full: 5_000,
    };
    scene.peer.desire(desired, scene.now);
    scene.run(Duration::from_secs(3));
    for lost in [2, 5, 61, 120, 200] {
        scene.sent.clear();
        scene.pictures.clear();
        scene.lost = Some(lost);
        scene.relay();
        scene.run(Duration::from_secs(1));
        assert!(scene.sent.len() > 200, "packet {lost}");
        let at_once = |at: &Instant| scene.sent.iter().filter(|other| *other == at).count();
        let burst = scene.sent.iter().map(at_once).max();
        assert!(burst < Some(100), "packet {lost}: {burst:?} at once");
        let whole = [PACKETS * PACKET_BYTES];
        assert_eq!(scene.pictures, whole, "packet {lost}");
    }
}
