//! Nothing is encoded nor sent while nobody watches (F468), picture and
//! sound, against a real server that tells which versions it wants.

use std::sync::Arc;
use std::time::Duration;

use super::super::fake::StereoBeep;
use super::proxy::LossyProxy;
use super::{Peer, TestCodecs, WAIT, first_frame_of, frames_until, server, small};

/// Fixed observation window of an absence: a slow machine cannot make it
/// fail wrongly.
const QUIET: Duration = Duration::from_millis(500);

#[tokio::test(flavor = "multi_thread")]
async fn nothing_is_encoded_nor_sent_while_nobody_watches() {
    let data = tempfile::tempdir().unwrap();
    let server = server(&data).await;
    let mut alice = Peer::join(&server, "alice").await;
    let mut bob = Peer::join(&server, "bob").await;
    alice.proxy = Some(LossyProxy::start().await);
    let codecs = Arc::new(TestCodecs::default());
    let (_, offer) = alice
        .start_share(
            small(),
            1,
            Box::new(StereoBeep::default()),
            Arc::clone(&codecs),
        )
        .await;
    alice.negotiate(offer).await;
    let mut connected = alice.share.connection_state();
    let connected = connected.wait_for(|connected| *connected);
    tokio::time::timeout(WAIT, connected)
        .await
        .expect("session established")
        .unwrap();
    let sent = |alice: &Peer| {
        let packets = alice.proxy.as_ref().unwrap().media_sent();
        (codecs.encoded(), packets)
    };
    tokio::time::sleep(QUIET).await;
    assert_eq!(sent(&alice), (0, 0), "nobody watches yet");

    // Watched, left, watched again: the picture and the sound follow.
    for _ in 0..2 {
        let mut audio = bob.watch(&mut alice).await;
        first_frame_of(&bob, 1).await;
        frames_until(&bob, 3).await;
        let heard = tokio::time::timeout(WAIT, audio.recv()).await;
        assert!(heard.expect("sound of the share").is_some());

        bob.watch_nothing().await;
        alice.follow_wanted().await;
        // What was being encoded or was in the queue leaves, then nothing: a
        // share still sent gives 50 sound packets a second.
        let silence = async {
            loop {
                let left = sent(&alice);
                tokio::time::sleep(QUIET).await;
                if sent(&alice) == left {
                    break;
                }
            }
        };
        tokio::time::timeout(WAIT, silence)
            .await
            .expect("still sent after the last viewer");
    }
}
