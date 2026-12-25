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

/// Size of the packets of a sound, about.
const SOUND_BYTES: usize = 100;

/// Packets of the large pictures relayed, about.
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
    /// State of the draw of the packets lost on their way to the client, 40 %
    /// of them; `None`: no loss.
    losses: Option<u32>,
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
            losses: None,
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
                        self.send_to_client(data);
                    }
                }
                Output::Event(Event::EgressBitrateEstimate(BweKind::Twcc { estimate, .. })) => {
                    let kbps = u32::try_from(estimate.as_u64() / 1000).unwrap();
                    self.peer.downlink.estimated(kbps, self.now);
                }
                Output::Event(_) => {}
            }
        }
    }

    fn send_to_client(&mut self, data: Vec<u8>) {
        if let Some(state) = &mut self.losses {
            *state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            if (*state >> 16) % 100 < 40 {
                return;
            }
        }
        self.to_client.push_back((self.now + self.delay, data));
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

    /// The server relays a key frame of this many bytes.
    fn relay(&mut self, bytes: usize) {
        let mut picture = vec![0, 0, 0, 1, 0x65];
        picture.resize(bytes, 0x5A);
        let writer = self.peer.link().rtc().writer(self.line).unwrap();
        let pt = writer.payload_params().next().unwrap().pt();
        let elapsed = (self.now - self.start).as_millis();
        let time = MediaTime::new(u64::try_from(elapsed).unwrap() * 90, Frequency::NINETY_KHZ);
        writer.write(pt, self.now, time, picture).unwrap();
        self.peer.downlink.relayed();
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
        scene.relay(PACKETS * PACKET_BYTES);
        scene.run(Duration::from_secs(1));
        assert!(scene.sent.len() > 200, "packet {lost}");
        let at_once = |at: &Instant| scene.sent.iter().filter(|other| *other == at).count();
        let burst = scene.sent.iter().map(at_once).max();
        assert!(burst < Some(100), "packet {lost}: {burst:?} at once");
        let whole = [PACKETS * PACKET_BYTES];
        assert_eq!(scene.pictures, whole, "packet {lost}");
    }
}

const DESIRED: Desired = Desired {
    asked: 5_000,
    full: 5_000,
};

/// Scene whose link gets slower and slower, until little can be served, then
/// is good again.
fn congested() -> Scene {
    let mut scene = Scene::new(Duration::from_millis(20));
    scene.peer.desire(DESIRED, scene.now);
    while estimate(&scene) > 500 {
        scene.relay(4 * PACKET_BYTES);
        scene.run(Duration::from_millis(33));
        scene.delay += Duration::from_millis(5);
        assert!(scene.delay < Duration::from_secs(5), "never congested");
    }
    scene.delay = Duration::from_millis(20);
    scene
}

fn estimate(scene: &Scene) -> u32 {
    scene.peer.downlink.estimate().unwrap()
}

/// F487: everything is cut while the link gets slower and slower. Nothing is
/// sent any more, so the viewer reports nothing: the link, good again, is found
/// all the same.
#[tokio::test]
async fn a_link_left_congested_with_nothing_to_send_is_found_again() {
    let mut scene = congested();
    let cut = scene.now;
    let mut outbox = outbox().await;
    while estimate(&scene) < DESIRED.full {
        let late = scene.now > cut + Duration::from_secs(20);
        assert!(!late, "still {} kbit/s", estimate(&scene));
        scene.run(Duration::from_millis(50));
        scene.peer.advance(scene.now, &mut outbox, &mut Vec::new());
    }
}

async fn outbox() -> Outbox {
    let socket = tokio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap();
    Outbox::new(Arc::new(socket))
}

/// F487: the same after a link that lost packets, while the sound alone is
/// sent: its small packets tell little of the link. Not every loss leaves the
/// estimation stuck, hence the number of them.
#[tokio::test]
async fn a_link_left_lossy_with_only_a_sound_to_send_is_found_again() {
    let mut outbox = outbox().await;
    for seed in 0..24 {
        let mut scene = Scene::new(Duration::from_millis(20));
        scene.peer.desire(DESIRED, scene.now);
        scene.losses = Some(seed);
        let good_again = scene.now + Duration::from_secs(5);
        while scene.now < good_again {
            let cut = scene.peer.downlink.estimate() < Some(600);
            scene.relay(if cut { SOUND_BYTES } else { 4 * PACKET_BYTES });
            scene.run(Duration::from_millis(if cut { 20 } else { 33 }));
            scene.peer.advance(scene.now, &mut outbox, &mut Vec::new());
        }
        scene.losses = None;
        while estimate(&scene) < DESIRED.full {
            let late = scene.now > good_again + Duration::from_secs(40);
            assert!(!late, "seed {seed}: still {} kbit/s", estimate(&scene));
            scene.relay(SOUND_BYTES);
            scene.run(Duration::from_millis(20));
            scene.peer.advance(scene.now, &mut outbox, &mut Vec::new());
        }
    }
}
