//! Négociation de la session `screen` avec un `Rtc` str0m dans le rôle du
//! serveur : offres successives, refus et réponse inacceptable.

use disvoice_protocol::ShareAudio;
use str0m::change::SdpOffer;

use super::*;

async fn client() -> Transport {
    let socket = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let (connected, _) = watch::channel(false);
    Transport::new(socket, connected).unwrap()
}

/// Pair qui répond aux offres, comme le serveur (ICE-lite).
fn server() -> Rtc {
    Rtc::builder()
        .set_crypto_provider(Arc::new(str0m::crypto::from_feature_flags()))
        .set_ice_lite(true)
        .build(Instant::now())
}

fn answer(server: &mut Rtc, offer: &str) -> String {
    let offer = SdpOffer::from_sdp_string(offer).unwrap();
    server
        .sdp_api()
        .accept_offer(offer)
        .unwrap()
        .to_sdp_string()
}

fn lines(sdp: &str, wanted: &str) -> usize {
    sdp.lines().filter(|line| *line == wanted).count()
}

#[tokio::test]
async fn a_track_wanted_while_an_offer_waits_leaves_with_the_answer() {
    let (mut client, mut server) = (client().await, server());
    let first = client.want(ScreenTracks::watching()).unwrap().unwrap();
    assert_eq!(lines(&first, "a=recvonly"), 2);
    // Le spectateur se met à partager avant la réponse : rien ne part.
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
    // Rien n'est redemandé de soi-même, mais un nouveau visionnage repart.
    assert!(client.want(ScreenTracks::default()).unwrap().is_none());
    let offer = client.want(ScreenTracks::watching()).unwrap().unwrap();
    assert!(
        client
            .accept_answer(&answer(&mut server, &offer))
            .unwrap()
            .is_none()
    );
    assert!(client.negotiation.mids().video_in.is_some());
    // Un refus sans offre en attente ne change rien.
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
    // Pistes demandées pendant l'attente : elles partent tout de suite.
    let offer = client.want(ScreenTracks::watching()).unwrap().unwrap();
    let sharing = ScreenTracks::sharing(ShareAudio::Silent);
    assert!(client.want(sharing).unwrap().is_none());
    let next = client.accept_answer("v=0\r\nillisible").unwrap();
    let next = next.expect("offre des pistes demandées depuis");
    assert_eq!(lines(&next, "a=sendonly"), 1);
    assert_eq!(lines(&next, "a=recvonly"), 0);
    assert!(
        client
            .accept_answer(&answer(&mut server, &next))
            .unwrap()
            .is_none()
    );
    // L'offre refusée n'a rien laissé derrière elle : regarder repart.
    assert!(client.want(ScreenTracks::watching()).unwrap().is_some());
    drop(offer);
}
