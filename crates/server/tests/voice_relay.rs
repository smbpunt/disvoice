//! Relais vocal de bout en bout, sur un vrai serveur en boucle locale :
//! trois clients dans un canal s'entendent deux à deux (et pas eux-mêmes),
//! un client d'un autre canal n'entend rien d'eux, un client hors du vocal
//! voit la présence (F12) sans recevoir de signalisation WebRTC.

mod common;
mod voice_common;

use std::cell::Cell;
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use disvoice_protocol::{ChannelId, ServerMessage, UserId};
use voice_common::{ENOUGH, Member, RUN_TIMEOUT, Speaker, VoiceServer, converse, start};

/// Fait parler un participant jusqu'à ce que tous soient servis ; rend ce
/// qu'il a reçu par locuteur.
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
    // Témoin connecté mais hors du vocal.
    let mut watcher = Member::connect(&server, "temoin").await;
    let satisfied = Arc::new(AtomicUsize::new(0));
    let total = 4;
    let (lobby, other) = (server.lobby, server.other);
    let tasks: Vec<_> = [
        ("alice", lobby, 2),
        ("bob", lobby, 2),
        ("carole", lobby, 2),
        // Seul dans un autre canal : n'attend personne.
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
            "{user} doit entendre les deux autres, et eux seuls"
        );
        assert!(received.values().all(|count| *count >= ENOUGH));
    }
    let (_, dave_heard) = &results[3];
    assert!(
        dave_heard.is_empty(),
        "un autre canal n'entend rien : {dave_heard:?}"
    );

    let everyone: Vec<UserId> = results.iter().map(|(id, _)| *id).collect();
    witness_sees_arrivals_only(&mut watcher, everyone).await;
}

/// Le témoin, hors du vocal, voit les arrivées sans signalisation WebRTC.
async fn witness_sees_arrivals_only(watcher: &mut Member, mut everyone: Vec<UserId>) {
    let mut joined = Vec::new();
    while joined.len() < everyone.len() {
        match watcher.expect(|_| true).await {
            ServerMessage::VoiceJoined { user_id, .. } => joined.push(user_id),
            ServerMessage::SdpOffer { .. }
            | ServerMessage::SdpAnswer { .. }
            | ServerMessage::VoiceTrack { .. } => panic!("signalisation reçue hors du vocal"),
            _ => {}
        }
    }
    joined.sort();
    everyone.sort();
    assert_eq!(joined, everyone);
}

/// Un départ retire la piste chez les autres (renégociation), et un retour
/// en ajoute une nouvelle : l'audio reprend.
#[tokio::test]
async fn departure_and_return_are_renegotiated() {
    let server = start().await;
    let mut alice = Speaker::join(&server, "alice", server.lobby).await;
    let mut bob = Speaker::join(&server, "bob", server.lobby).await;
    converse(&mut alice, &mut bob).await;

    // Bob quitte le canal : alice reçoit une offre qui retire sa piste et
    // n'entend plus rien.
    bob.leave().await;
    // Les trames déjà en route au moment du départ sont écoulées d'abord.
    alice.run_until(Duration::from_millis(300), |_| false).await;
    alice.received.clear();
    alice.run_until(Duration::from_secs(1), |_| false).await;
    assert!(
        alice.received.is_empty(),
        "bob est parti : {:?}",
        alice.received
    );

    // Retour de bob avec une nouvelle session : nouvelle piste, l'audio reprend.
    bob.rejoin(server.lobby).await;
    converse(&mut alice, &mut bob).await;
}
