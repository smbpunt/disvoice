//! Voice relay end to end, on a real server on loopback:
//! three clients in a channel hear each other two by two (and not themselves),
//! a client of another channel hears nothing of them, a client out of voice
//! sees the presence (F12) without receiving WebRTC signaling.

mod common;
mod voice_common;

use std::cell::Cell;
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use disvoice_protocol::{ChannelId, ServerMessage, UserId};
use voice_common::{ENOUGH, Member, RUN_TIMEOUT, Speaker, VoiceServer, converse, start};

/// Makes a participant talk until everyone is served; returns what
/// they received per speaker.
async fn speak(
    server: Arc<VoiceServer>,
    nickname: &'static str,
    channel: ChannelId,
    expected_peers: usize,
    satisfied: Arc<AtomicUsize>,
    total: usize,
) -> (UserId, HashMap<UserId, usize>) {
    let mut speaker = Speaker::join(&server, nickname, channel).await;
    let marked = Cell::new(false);
    speaker
        .run_until(RUN_TIMEOUT, move |speaker| {
            let served = speaker.received.len() >= expected_peers
                && speaker.received.values().all(|count| *count >= ENOUGH);
            if served && !marked.get() {
                marked.set(true);
                satisfied.fetch_add(1, Ordering::SeqCst);
            }
            satisfied.load(Ordering::SeqCst) == total
        })
        .await;
    let received = speaker.received.clone();
    speaker.session.close().await;
    (speaker.member.user_id, received)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn three_clients_hear_each_other_and_only_each_other() {
    let server = Arc::new(start().await);
    // Witness connected but out of voice.
    let mut watcher = Member::connect(&server, "temoin").await;
    let satisfied = Arc::new(AtomicUsize::new(0));
    let total = 4;
    let (lobby, other) = (server.lobby, server.other);
    let tasks: Vec<_> = [
        ("alice", lobby, 2),
        ("bob", lobby, 2),
        ("carole", lobby, 2),
        // Alone in another channel: waits for nobody.
        ("dave", other, 0),
    ]
    .into_iter()
    .map(|(nickname, channel, peers)| {
        tokio::spawn(speak(
            Arc::clone(&server),
            nickname,
            channel,
            peers,
            Arc::clone(&satisfied),
            total,
        ))
    })
    .collect();
    let mut results = Vec::new();
    for task in tasks {
        results.push(task.await.unwrap());
    }
    assert_eq!(satisfied.load(Ordering::SeqCst), total, "{results:?}");

    let lobby_users: Vec<UserId> = results[..3].iter().map(|(id, _)| *id).collect();
    for (user, received) in &results[..3] {
        let mut heard: Vec<UserId> = received.keys().copied().collect();
        heard.sort();
        let mut expected: Vec<UserId> = lobby_users.iter().copied().filter(|u| u != user).collect();
        expected.sort();
        assert_eq!(
            heard, expected,
            "{user} must hear the other two, and only them"
        );
        assert!(received.values().all(|count| *count >= ENOUGH));
    }
    let (_, dave_heard) = &results[3];
    assert!(
        dave_heard.is_empty(),
        "another channel hears nothing: {dave_heard:?}"
    );

    let everyone: Vec<UserId> = results.iter().map(|(id, _)| *id).collect();
    witness_sees_arrivals_only(&mut watcher, everyone).await;
}

/// The witness, out of voice, sees the arrivals without WebRTC signaling.
async fn witness_sees_arrivals_only(watcher: &mut Member, mut everyone: Vec<UserId>) {
    let mut joined = Vec::new();
    while joined.len() < everyone.len() {
        match watcher.expect(|_| true).await {
            ServerMessage::VoiceJoined { user_id, .. } => joined.push(user_id),
            ServerMessage::SdpOffer { .. }
            | ServerMessage::SdpAnswer { .. }
            | ServerMessage::VoiceTrack { .. } => panic!("signaling received outside voice"),
            _ => {}
        }
    }
    joined.sort();
    everyone.sort();
    assert_eq!(joined, everyone);
}

/// A departure removes the track for the others (renegotiation), and a return
/// adds a new one: audio resumes.
#[tokio::test]
async fn departure_and_return_are_renegotiated() {
    let server = start().await;
    let mut alice = Speaker::join(&server, "alice", server.lobby).await;
    let mut bob = Speaker::join(&server, "bob", server.lobby).await;
    converse(&mut alice, &mut bob).await;

    // Bob leaves the channel: alice receives an offer that removes their track and
    // hears nothing anymore.
    bob.leave().await;
    // The frames already on their way at the time of departure are drained first.
    alice.run_until(Duration::from_millis(300), |_| false).await;
    alice.received.clear();
    alice.run_until(Duration::from_secs(1), |_| false).await;
    assert!(alice.received.is_empty(), "bob left: {:?}", alice.received);

    // Bob's return with a new session: new track, audio resumes.
    bob.rejoin(server.lobby).await;
    converse(&mut alice, &mut bob).await;
}
