//! Vocal et administration ensemble, sur un vrai serveur : suppression d'un
//! canal vocal occupé, expulsion et bannissement d'un participant, débit
//! réglé par un admin (F26), chat d'un canal vocal sans le rejoindre (F11,
//! F06).

mod common;
mod voice_common;

use std::time::Duration;

use common::Client;
use disvoice_protocol::{
    BanDuration, Bitrate, ClientMessage, ErrorCode, MessageBody, SelfVoice, ServerMessage,
    SpeakingState, UserId, VoiceLeaveReason,
};
use voice_common::{Member, Speaker, VoiceServer, WAIT, converse, left, start, start_with_admin};

/// Délai laissé au client pour constater la fermeture de sa session
/// WebRTC : bien moins que la perte d'ICE (une vingtaine de secondes), le
/// serveur doit donc lui avoir envoyé la fin de session.
const CLOSE_TIMEOUT: Duration = Duration::from_secs(5);

/// Serveur de test et son admin connecté.
async fn start_with_connected_admin() -> (VoiceServer, Member) {
    let client = Client::new();
    let server = start_with_admin(&client).await;
    let admin = Member::connect_as(&server, client, "chef").await;
    (server, admin)
}

/// Prochain `voice_left` reçu.
async fn next_departure(member: &mut Member) -> ServerMessage {
    member
        .expect(|message| matches!(message, ServerMessage::VoiceLeft { .. }))
        .await
}

/// Présence vocale vue par un client qui arrive sous ce pseudo.
async fn presence_seen_by(server: &VoiceServer, nickname: &str) -> usize {
    let newcomer = Member::connect(server, nickname).await;
    newcomer.connection.welcome().server.voice_states.len()
}

/// Supprimer un canal vocal occupé en fait sortir les participants : tout
/// le monde reçoit `voice_left`, la présence se vide et le serveur ferme
/// leurs sessions WebRTC.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn deleting_an_occupied_voice_channel_empties_it() {
    let (server, mut admin) = start_with_connected_admin().await;
    let lobby = server.lobby;
    let mut watcher = Member::connect(&server, "temoin").await;
    let mut alice = Speaker::join(&server, "alice", lobby).await;
    let mut bob = Speaker::join(&server, "bob", lobby).await;
    converse(&mut alice, &mut bob).await;

    admin.connection.delete_channel(lobby).await.unwrap();

    let first = next_departure(&mut watcher).await;
    let second = next_departure(&mut watcher).await;
    let (alice_id, bob_id) = (alice.member.user_id, bob.member.user_id);
    let deleted = VoiceLeaveReason::Deleted;
    let (alice_left, bob_left) = (left(alice_id, lobby, deleted), left(bob_id, lobby, deleted));
    assert!(
        (first == alice_left && second == bob_left) || (first == bob_left && second == alice_left),
        "départs reçus : {first:?}, {second:?}"
    );

    for speaker in [&mut alice, &mut bob] {
        let me = speaker.member.user_id;
        let own = speaker
            .member
            .expect(|message| matches!(message, ServerMessage::VoiceLeft { user_id, .. } if *user_id == me))
            .await;
        assert_eq!(own, left(me, lobby, deleted));
        // Plus de place dans le vocal côté serveur…
        let speaking = ClientMessage::SetSpeaking {
            state: SpeakingState::Speaking,
        };
        assert_eq!(
            speaker.member.request(speaking).await,
            Err(ErrorCode::InvalidState)
        );
        // … et la session WebRTC est fermée : le client le constate.
        assert!(
            speaker.wait_closed(CLOSE_TIMEOUT).await,
            "session WebRTC de {me} toujours ouverte"
        );
    }
    assert_eq!(presence_seen_by(&server, "carole").await, 0);
}

/// L'expulsion et le bannissement font quitter le vocal (F136) : le
/// `voice_left` porte sa raison et part avant `user_disconnected`, pour
/// les témoins comme pour la cible, qui le reçoit avant `disconnected`.
#[tokio::test]
async fn kicked_or_banned_users_leave_voice() {
    let (server, mut admin) = start_with_connected_admin().await;
    let lobby = server.lobby;
    let mut watcher = Member::connect(&server, "temoin").await;
    let mut alice = Member::connect(&server, "alice").await;
    let mut bob = Member::connect(&server, "bob").await;
    for member in [&mut alice, &mut bob] {
        let join = ClientMessage::JoinVoice {
            channel_id: lobby,
            self_voice: SelfVoice::Open,
        };
        member.request(join).await.unwrap();
    }
    assert_eq!(presence_seen_by(&server, "carole").await, 2);

    admin.connection.kick(alice.user_id).await.unwrap();
    let kicked = left(alice.user_id, lobby, VoiceLeaveReason::Kicked);
    assert_eq!(
        departure_then_gone(&mut watcher, alice.user_id).await,
        kicked
    );
    assert_eq!(own_departure_then_end(&mut alice).await, kicked);

    let ban = BanDuration::Permanent;
    admin.connection.ban(bob.user_id, ban).await.unwrap();
    let banned = left(bob.user_id, lobby, VoiceLeaveReason::Banned);
    assert_eq!(departure_then_gone(&mut watcher, bob.user_id).await, banned);
    assert_eq!(own_departure_then_end(&mut bob).await, banned);
    assert_eq!(presence_seen_by(&server, "dave").await, 0);
}

/// Premier message reçu sur le départ de `user` : son `voice_left`, que
/// `user_disconnected` doit suivre.
async fn departure_then_gone(watcher: &mut Member, user: UserId) -> ServerMessage {
    let about = |message: &ServerMessage| {
        matches!(message,
            ServerMessage::VoiceLeft { user_id, .. } | ServerMessage::UserDisconnected { user_id }
                if *user_id == user)
    };
    let first = watcher.expect(about).await;
    let then = watcher.expect(about).await;
    assert_eq!(then, ServerMessage::UserDisconnected { user_id: user });
    first
}

/// Côté cible : son propre `voice_left`, puis `disconnected`.
async fn own_departure_then_end(target: &mut Member) -> ServerMessage {
    let me = target.user_id;
    let ending = |message: &ServerMessage| {
        matches!(message, ServerMessage::VoiceLeft { user_id, .. } if *user_id == me)
            || matches!(message, ServerMessage::Disconnected { .. })
    };
    let first = target.expect(ending).await;
    let then = target.expect(ending).await;
    assert!(
        matches!(then, ServerMessage::Disconnected { .. }),
        "{then:?}"
    );
    first
}

/// F26 de bout en bout : un client en vocal voit le débit réglé par un
/// admin sur son canal, et règle son encodeur dessus.
#[tokio::test]
async fn bitrate_set_by_admin_reaches_the_client_in_voice() {
    let (server, mut admin) = start_with_connected_admin().await;
    let other = server.other;
    let mut alice = Speaker::join(&server, "alice", other).await;
    let kbps = |speaker: &Speaker| speaker.state.active_bitrate().map(Bitrate::kbps);
    alice
        .run_until(WAIT, |speaker| kbps(speaker) == Some(96))
        .await;
    assert_eq!(alice.state.active_voice_channel(), Some(other));
    assert_eq!(kbps(&alice), Some(96));

    let bitrate = Bitrate::from_kbps(48).unwrap();
    admin
        .connection
        .set_channel_bitrate(other, bitrate)
        .await
        .unwrap();
    alice
        .run_until(WAIT, |speaker| kbps(speaker) == Some(48))
        .await;
    assert_eq!(kbps(&alice), Some(48));
}

/// F11, F06 : le chat d'un canal vocal se lit et s'écrit sans rejoindre le
/// vocal.
#[tokio::test]
async fn voice_channel_chat_works_without_joining_voice() {
    let server = start().await;
    let lobby = server.lobby;
    let mut alice = Member::connect(&server, "alice").await;
    let mut bob = Member::connect(&server, "bob").await;
    let body = MessageBody::new("on lance une partie ?").unwrap();
    alice
        .connection
        .send_message(lobby, body.clone())
        .await
        .unwrap();

    let created = bob
        .expect(|message| matches!(message, ServerMessage::MessageCreated { .. }))
        .await;
    let ServerMessage::MessageCreated { message } = created else {
        unreachable!("filtré par expect");
    };
    assert_eq!(message.channel_id, lobby);
    assert_eq!(message.author_id, alice.user_id);
    assert_eq!(message.body, body);

    let page = bob.connection.fetch_history(lobby, None).await.unwrap();
    assert_eq!(page.messages, vec![message]);
    assert_eq!(presence_seen_by(&server, "carole").await, 0);
}
