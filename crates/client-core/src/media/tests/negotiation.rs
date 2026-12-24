//! Negotiation of the `screen` session against a real server: refused
//! offer, tracks added during an offer, key frame of a track
//! added to an already established session, and peer that watches and shares.

use std::sync::atomic::Ordering;
use std::time::Duration;

use disvoice_protocol::{ClientMessage, ErrorCode, ServerMessage, UserId, ViewMark};

use super::super::fake::{NoShareAudio, OpenH264Encoder, StereoBeep};
use super::{CountingEncoder, Peer, WAIT, first_frame_of, frames_until, server, small};
use crate::media::ScreenShare;
use crate::media::share::full_view;

/// Minimum quality of a received image, in dB.
const MIN_PSNR: f64 = 30.0;

/// B1: the watched share stops before the server handles the viewer's
/// offer; the refused offer does not prevent watching afterwards.
#[tokio::test(flavor = "multi_thread")]
async fn a_refused_offer_does_not_block_the_next_watch() {
    let data = tempfile::tempdir().unwrap();
    let server = server(&data).await;
    let mut alice = Peer::join(&server, "alice").await;
    let mut bob = Peer::join(&server, "bob").await;
    alice
        .share_pattern(small(), 1, Box::new(NoShareAudio))
        .await;
    let (offer, _audio) = bob.start_watch(alice.id()).await;
    let offer = offer.expect("bob's first offer");

    alice
        .request(ClientMessage::StopShare {
            user_id: alice.id(),
        })
        .await;
    alice.share.stop_sharing().await;
    let stopped = bob
        .expect(|message| matches!(message, ServerMessage::ShareStopped { .. }))
        .await;
    bob.share.handle_server_message(&stopped).await.unwrap();

    let id = bob.connection.send(offer).await.unwrap();
    bob.share.offer_sent(id);
    let refused = bob
        .expect(|message| {
            matches!(message, ServerMessage::Error { request_id, .. } if *request_id == Some(id))
                || matches!(message, ServerMessage::SdpAnswer { .. })
        })
        .await;
    assert!(
        matches!(
            refused,
            ServerMessage::Error {
                error: ErrorCode::InvalidState,
                ..
            }
        ),
        "{refused:?}"
    );
    let next = bob.share.handle_server_message(&refused).await.unwrap();
    assert!(next.is_none(), "nothing is asked again by itself");

    // Alice shares again: bob watches her, with a new offer.
    alice
        .share_pattern(small(), 3, Box::new(NoShareAudio))
        .await;
    let (offer, _audio) = bob.start_watch(alice.id()).await;
    assert!(offer.is_some(), "the refused offer blocks the next one");
    bob.negotiate(offer).await;
    let first = first_frame_of(&bob, 3).await;
    assert!(first.psnr > MIN_PSNR, "{first:?}");
}

/// A2: an already connected viewer who starts sharing encodes nothing
/// before their sending track is negotiated, and their share arrives; the
/// sharer who starts watching keeps sharing.
#[tokio::test(flavor = "multi_thread")]
async fn a_peer_watches_then_shares_and_a_sharer_starts_watching() {
    let data = tempfile::tempdir().unwrap();
    let server = server(&data).await;
    let mut alice = Peer::join(&server, "alice").await;
    let mut bob = Peer::join(&server, "bob").await;
    alice
        .share_pattern(small(), 1, Box::new(NoShareAudio))
        .await;
    let _audio = bob.watch(alice.id()).await;
    first_frame_of(&bob, 1).await;

    let (encoder, encoded) = CountingEncoder::new();
    let (_, offer) = bob
        .start_share(small(), 2, Box::new(NoShareAudio), Box::new(encoder))
        .await;
    // Session established, but track not yet negotiated: nothing is encoded
    // (the key frame would be lost and counted as gone). Fixed
    // observation window of an absence: a slow machine cannot make it
    // fail wrongly.
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(
        encoded.load(Ordering::Relaxed),
        0,
        "image encoded too early"
    );
    bob.negotiate(offer).await;

    // Alice, who shares, starts watching bob.
    let _audio = alice.watch(bob.id()).await;
    let first = first_frame_of(&alice, 2).await;
    assert!(first.psnr > MIN_PSNR, "{first:?}");
    assert!(encoded.load(Ordering::Relaxed) > 0);
    // Bob voit toujours Alice.
    let frames = frames_until(&bob, 3).await;
    assert!(frames.iter().all(|frame| frame.tag == 1));
}

/// A4: tracks requested while an offer awaits its answer; they
/// go out with the offer returned by that answer.
#[tokio::test(flavor = "multi_thread")]
async fn tracks_wanted_while_an_offer_waits_leave_with_the_next_offer() {
    let data = tempfile::tempdir().unwrap();
    let server = server(&data).await;
    let mut carol = Peer::join(&server, "carol").await;
    let mut bob = Peer::join(&server, "bob").await;
    carol
        .share_pattern(small(), 1, Box::new(StereoBeep::default()))
        .await;
    let (_, sharing) = bob
        .start_share(
            small(),
            2,
            Box::new(NoShareAudio),
            Box::new(OpenH264Encoder::default()),
        )
        .await;
    let (watching, _audio) = bob.start_watch(carol.id()).await;
    assert!(watching.is_none(), "two offers at once");
    bob.negotiate(sharing).await;

    first_frame_of(&bob, 1).await;
    let _audio = carol.watch(bob.id()).await;
    first_frame_of(&carol, 2).await;
}

/// Receiving track added to an already established session: the server
/// relays there as soon as its answer, which str0m discards until it is applied.
/// Answer delayed by 100 ms: the first image shown starts from a key
/// frame (faithful) and arrives soon after the answer is applied.
#[tokio::test(flavor = "multi_thread")]
async fn a_track_added_to_an_open_session_shows_a_keyframe_quickly() {
    let data = tempfile::tempdir().unwrap();
    let server = server(&data).await;
    let mut alice = Peer::join(&server, "alice").await;
    let mut bob = Peer::join(&server, "bob").await;
    alice
        .share_pattern(small(), 1, Box::new(StereoBeep::default()))
        .await;
    bob.share_pattern(small(), 2, Box::new(NoShareAudio)).await;
    let mut connected = bob.share.connection_state();
    tokio::time::timeout(WAIT, connected.wait_for(|connected| *connected))
        .await
        .expect("bob's session established")
        .unwrap();

    bob.answer_delay = Duration::from_millis(100);
    let _audio = bob.watch(alice.id()).await;
    let first = first_frame_of(&bob, 1).await;
    // Requirement: the image arrives quickly once the answer is applied, without
    // waiting for retries. Measured from the answer's application
    // (100 ms delay and round trips excluded): about 0.2 s at rest,
    // up to 1.4 s recorded on the low-power cores alone with the
    // other tests in parallel (software encoding and decoding). Bounded at
    // 2 s: the margin of a slow machine, under what several periodic
    // server retries would cost (one every 500 ms). The request
    // made as soon as the answer is proven separately, without a clock
    // (`an_answer_applied_before_the_first_keyframe_asks_for_one`).
    let elapsed = bob.answered_at.expect("answer applied").elapsed();
    assert!(first.psnr > MIN_PSNR, "first image damaged: {first:?}");
    assert!(
        elapsed < Duration::from_secs(2),
        "first image {elapsed:?} after the answer"
    );
}

/// Each request to watch has its own number, even for the same share: what
/// the server still sends of the previous view can be told apart.
#[tokio::test]
async fn each_requested_view_has_a_new_mark() {
    let me = UserId::new(1).unwrap();
    let sharer = UserId::new(2).unwrap();
    let local = std::net::Ipv4Addr::LOCALHOST.into();
    let mut share = ScreenShare::open(local, me).await.unwrap();
    for number in 1..=3 {
        let request = share.request_watch(sharer).await.unwrap();
        assert_eq!(request, full_view(sharer, ViewMark(number)).unwrap());
    }
    share.close().await;
}
