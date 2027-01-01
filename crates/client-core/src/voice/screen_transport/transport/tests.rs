//! Negotiation of the `screen` session with a str0m `Rtc` in the role of
//! the server: successive offers, refusal and unacceptable answer.

use disvoice_protocol::{TrackRole, VideoKind, VideoSlot, VideoVersion, WantedVersions};
use str0m::RtcConfig;
use str0m::change::SdpOffer;

use super::*;
use crate::media::{EncodedFrame, FrameKind};
use crate::voice::screen_transport::outgoing::Content;
use crate::voice::screen_transport::{ScreenOffer, SenderSignals, TrackGroup};

mod link;
mod receiving;

const WATCHING: TrackGroup = TrackGroup::Received(VideoSlot::FIRST);
const SHARING: TrackGroup = TrackGroup::Sent(VideoKind::Share);

async fn client() -> Transport {
    let socket = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let (connected, _) = watch::channel(false);
    Transport::new(socket, connected).unwrap()
}

/// Peer that answers the offers, like the server (ICE-lite).
fn server() -> Rtc {
    server_with(|config| config)
}

/// Same, its configuration completed.
fn server_with(complete: impl FnOnce(RtcConfig) -> RtcConfig) -> Rtc {
    let config = Rtc::builder()
        .set_crypto_provider(Arc::new(str0m::crypto::from_feature_flags()))
        .set_ice_lite(true);
    complete(config).build(Instant::now())
}

fn answer(server: &mut Rtc, offer: &ScreenOffer) -> String {
    let offer = SdpOffer::from_sdp_string(&offer.sdp).unwrap();
    server
        .sdp_api()
        .accept_offer(offer)
        .unwrap()
        .to_sdp_string()
}

/// Active lines of an offer in this direction (`"a=sendonly"`); each of
/// its active lines has its role.
fn lines(offer: &ScreenOffer, wanted: &str) -> usize {
    let count = |wanted: &str| offer.sdp.lines().filter(|line| *line == wanted).count();
    let active = count("a=sendonly") + count("a=recvonly");
    assert_eq!(offer.tracks.len(), active, "{:?}", offer.tracks);
    for track in &offer.tracks {
        assert_eq!(count(&format!("a=mid:{}", track.mid.as_str())), 1);
    }
    count(wanted)
}

/// Are all the tracks of this group negotiated?
fn negotiated(client: &Transport, group: TrackGroup) -> bool {
    let lines = client.negotiation.lines();
    group.roles().iter().all(|role| lines.mid(*role).is_some())
}

#[tokio::test]
async fn a_track_wanted_while_an_offer_waits_leaves_with_the_answer() {
    let (mut client, mut server) = (client().await, server());
    let first = client.want(&[WATCHING]).unwrap().unwrap();
    assert_eq!(lines(&first, "a=recvonly"), 2);
    // The viewer starts sharing before the answer: nothing leaves.
    assert!(client.want(&[SHARING]).unwrap().is_none());
    let next = client.accept_answer(&answer(&mut server, &first));
    let next = next.unwrap().expect("offre suivante");
    assert_eq!(lines(&next, "a=sendonly"), 3);
    assert_eq!(lines(&next, "a=recvonly"), 2);
    assert!(
        client
            .accept_answer(&answer(&mut server, &next))
            .unwrap()
            .is_none()
    );
    for group in [SHARING, WATCHING] {
        assert!(negotiated(&client, group), "{group:?}");
    }
}

#[tokio::test]
async fn a_refused_offer_lets_a_new_one_leave() {
    let (mut client, mut server) = (client().await, server());
    client.want(&[WATCHING]).unwrap().unwrap();
    assert!(client.refuse().unwrap().is_none());
    // Nothing is requested again on its own, but a new viewing starts again.
    assert!(client.want(&[]).unwrap().is_none());
    let offer = client.want(&[WATCHING]).unwrap().unwrap();
    assert!(
        client
            .accept_answer(&answer(&mut server, &offer))
            .unwrap()
            .is_none()
    );
    assert!(negotiated(&client, WATCHING));
    // A refusal without a pending offer changes nothing.
    assert!(client.refuse().unwrap().is_none());
    assert!(negotiated(&client, WATCHING));
}

#[tokio::test]
async fn an_unacceptable_answer_cancels_the_offer() {
    let (mut client, mut server) = (client().await, server());
    client.want(&[WATCHING]).unwrap().unwrap();
    assert!(client.accept_answer("v=0\r\nillisible").is_err());
    assert!(!negotiated(&client, WATCHING));
    // Tracks requested while waiting: they leave right away.
    let offer = client.want(&[WATCHING]).unwrap().unwrap();
    assert!(client.want(&[SHARING]).unwrap().is_none());
    let next = client.accept_answer("v=0\r\nillisible").unwrap();
    let next = next.expect("offer for the tracks requested since");
    assert_eq!(lines(&next, "a=sendonly"), 3);
    assert_eq!(lines(&next, "a=recvonly"), 0);
    assert!(
        client
            .accept_answer(&answer(&mut server, &next))
            .unwrap()
            .is_none()
    );
    // The refused offer left nothing behind: watching starts again.
    assert!(client.want(&[WATCHING]).unwrap().is_some());
    drop(offer);
}

fn picture(from: &Arc<SenderSignals>, version: VideoVersion) -> Media {
    let frame = EncodedFrame::new(vec![0, 0, 0, 1, 0x65], FrameKind::Key, Duration::ZERO).unwrap();
    Media {
        from: Arc::clone(from),
        content: Content::Picture(version, frame),
    }
}

/// F468: a frame that cannot go out makes a key frame due on its version
/// alone; what a replaced share left in the queue is dropped without a word.
#[tokio::test]
async fn a_lost_frame_asks_for_a_key_frame_of_its_version_only() {
    let mut client = client().await;
    let full = WantedVersions::new(vec![VideoVersion::Full]).unwrap();
    let signals = || Arc::new(SenderSignals::new(VideoKind::Share, &full, Arc::default()));
    let (old, current) = (signals(), signals());
    let asked = |signals: &SenderSignals| {
        [VideoVersion::Full, VideoVersion::Light].map(|kind| signals.version(kind).take_keyframe())
    };
    assert_eq!(
        (asked(&old), asked(&current)),
        ([true, false], [true, false])
    );
    client.plug_sender(VideoKind::Share, Some(Arc::clone(&current)));
    client.send(picture(&old, VideoVersion::Full));
    assert_eq!((asked(&old), asked(&current)), ([false; 2], [false; 2]));
    // No track yet.
    client.send(picture(&current, VideoVersion::Full));
    assert_eq!(asked(&current), [true, false]);
    // Nobody receives this one any more.
    client.send(picture(&current, VideoVersion::Light));
    assert_eq!(asked(&current), [false, true]);
}

/// The server's request for a key frame reaches the version its track
/// carries.
#[tokio::test]
async fn a_key_frame_request_reaches_the_version_of_its_track() {
    let (mut client, mut server) = (client().await, server());
    let offer = client.want(&[SHARING]).unwrap().unwrap();
    client.accept_answer(&answer(&mut server, &offer)).unwrap();
    let none = WantedVersions::default();
    let signals = Arc::new(SenderSignals::new(VideoKind::Share, &none, Arc::default()));
    client.plug_sender(VideoKind::Share, Some(Arc::clone(&signals)));
    let mid = |role| client.negotiation.lines().mid(role).unwrap();
    for (role, asked) in [
        (TrackRole::ShareFull, [true, false]),
        (TrackRole::ShareLight, [false, true]),
        (TrackRole::ShareAudio, [false, false]),
    ] {
        client.keyframe_asked(mid(role));
        let taken = [VideoVersion::Full, VideoVersion::Light]
            .map(|version| signals.version(version).take_keyframe());
        assert_eq!(taken, asked, "{role:?}");
    }
}

/// F457: a share and a webcam on one session: each is asked for its own key
/// frames and has its part of the link; without the webcam, the share goes on.
#[tokio::test]
async fn a_share_and_a_webcam_share_the_session_without_mixing() {
    const FULL: VideoVersion = VideoVersion::Full;
    let (mut client, mut server) = (client().await, server());
    let filming = TrackGroup::Sent(VideoKind::Webcam);
    let offer = client.want(&[SHARING, filming]).unwrap().unwrap();
    assert_eq!(lines(&offer, "a=sendonly"), 5);
    client.accept_answer(&answer(&mut server, &offer)).unwrap();
    let full = WantedVersions::new(vec![FULL]).unwrap();
    let [share, webcam] = [VideoKind::Share, VideoKind::Webcam].map(|kind| {
        let signals = Arc::new(SenderSignals::new(kind, &full, Arc::default()));
        client.plug_sender(kind, Some(Arc::clone(&signals)));
        assert!(signals.version(FULL).take_keyframe(), "first image");
        signals
    });
    let mid = client.negotiation.lines().mid(TrackRole::WebcamFull);
    client.keyframe_asked(mid.unwrap());
    assert!(webcam.version(FULL).take_keyframe());
    assert!(!share.version(FULL).take_keyframe());

    let demand = |full| crate::media::VideoDemand { full, light: None };
    let both = Demand {
        share: demand(Some(4_000)),
        webcam: demand(Some(1_500)),
    };
    client.desire(both, Instant::now());
    client.estimated(Bitrate::kbps(4_000));
    let room = |signals: &SenderSignals| signals.version(FULL).room_kbps().unwrap();
    assert!(room(&webcam) >= 1_500);
    assert_eq!(room(&webcam) - room(&share), 1_500);

    client.plug_sender(VideoKind::Webcam, None);
    let left = Demand {
        share: demand(Some(4_000)),
        ..Demand::default()
    };
    client.desire(left, Instant::now());
    assert_eq!(room(&share), room(&webcam), "what the webcam had");
    // What the webcam left in the queue is dropped without a word.
    client.send(picture(&webcam, FULL));
    assert!(!webcam.version(FULL).take_keyframe());
}

/// The slot taken stands for an order on its way while the session ends by
/// itself: the engine waits for its answer.
#[tokio::test]
async fn an_order_given_as_the_session_ends_is_let_go() {
    let mut client = client().await;
    client.rtc.disconnect();
    let (orders, received) = mpsc::channel(1);
    let (_media, queued) = mpsc::channel(1);
    let on_its_way = orders.reserve().await.unwrap();
    let session = tokio::spawn(client.run(received, queued));
    orders.closed().await;
    let (reply, answer) = tokio::sync::oneshot::channel();
    on_its_way.send(Order::Refused(reply));
    let answered = tokio::time::timeout(Duration::from_secs(30), answer).await;
    assert!(answered.expect("let go").is_err());
    session.await.unwrap();
}
