//! Negotiation of the `screen` session with a str0m `Rtc` in the role of
//! the server: successive offers, refusal and unacceptable answer.

use disvoice_protocol::ShareAudio;
use str0m::change::SdpOffer;

use super::*;
use crate::voice::screen_transport::{ScreenOffer, ScreenTracks};

async fn client() -> Transport {
    let socket = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let (connected, _) = watch::channel(false);
    Transport::new(socket, connected).unwrap()
}

/// Peer that answers the offers, like the server (ICE-lite).
fn server() -> Rtc {
    Rtc::builder()
        .set_crypto_provider(Arc::new(str0m::crypto::from_feature_flags()))
        .set_ice_lite(true)
        .build(Instant::now())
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

#[tokio::test]
async fn a_track_wanted_while_an_offer_waits_leaves_with_the_answer() {
    let (mut client, mut server) = (client().await, server());
    let first = client.want(ScreenTracks::watching()).unwrap().unwrap();
    assert_eq!(lines(&first, "a=recvonly"), 2);
    // The viewer starts sharing before the answer: nothing leaves.
    let sharing = ScreenTracks::sharing(ShareAudio::WithAudio);
    assert!(client.want(sharing).unwrap().is_none());
    let next = client.accept_answer(&answer(&mut server, &first));
    let next = next.unwrap().expect("offre suivante");
    assert_eq!(lines(&next, "a=sendonly"), 2);
    assert_eq!(lines(&next, "a=recvonly"), 2);
    assert!(
        client
            .accept_answer(&answer(&mut server, &next))
            .unwrap()
            .is_none()
    );
    let mids = client.negotiation.mids();
    assert!(mids.video_out.is_some() && mids.audio_out.is_some());
    assert!(mids.video_in.is_some() && mids.audio_in.is_some());
}

#[tokio::test]
async fn a_refused_offer_lets_a_new_one_leave() {
    let (mut client, mut server) = (client().await, server());
    client.want(ScreenTracks::watching()).unwrap().unwrap();
    assert!(client.refuse().unwrap().is_none());
    // Nothing is requested again on its own, but a new viewing starts again.
    assert!(client.want(ScreenTracks::default()).unwrap().is_none());
    let offer = client.want(ScreenTracks::watching()).unwrap().unwrap();
    assert!(
        client
            .accept_answer(&answer(&mut server, &offer))
            .unwrap()
            .is_none()
    );
    assert!(client.negotiation.mids().video_in.is_some());
    // A refusal without a pending offer changes nothing.
    assert!(client.refuse().unwrap().is_none());
    assert!(client.negotiation.mids().video_in.is_some());
}

#[tokio::test]
async fn an_unacceptable_answer_cancels_the_offer() {
    let (mut client, mut server) = (client().await, server());
    client.want(ScreenTracks::watching()).unwrap().unwrap();
    assert!(client.accept_answer("v=0\r\nillisible").is_err());
    assert_eq!(
        client.negotiation.mids(),
        &super::super::tracks::Mids::default()
    );
    // Tracks requested while waiting: they leave right away.
    let offer = client.want(ScreenTracks::watching()).unwrap().unwrap();
    let sharing = ScreenTracks::sharing(ShareAudio::Silent);
    assert!(client.want(sharing).unwrap().is_none());
    let next = client.accept_answer("v=0\r\nillisible").unwrap();
    let next = next.expect("offer for the tracks requested since");
    assert_eq!(lines(&next, "a=sendonly"), 1);
    assert_eq!(lines(&next, "a=recvonly"), 0);
    assert!(
        client
            .accept_answer(&answer(&mut server, &next))
            .unwrap()
            .is_none()
    );
    // The refused offer left nothing behind: watching starts again.
    assert!(client.want(ScreenTracks::watching()).unwrap().is_some());
    drop(offer);
}
