//! Voice and administration together, on a real server: deletion of an
//! occupied voice channel, kick and ban of a participant, bitrate
//! set by an admin (F26), chat of a voice channel without joining it (F11,
//! F06).

mod common;
mod voice_common;

use std::time::Duration;

use common::Client;
use disvoice_protocol::{
    BanDuration, Bitrate, ClientMessage, ErrorCode, MessageBody, SelfVoice, ServerMessage,
    SettingValue, SpeakingState, UserId, VoiceLeaveReason,
};
use voice_common::{Member, Speaker, VoiceServer, WAIT, converse, left, start, start_with_admin};

/// Delay given to the client to notice the closing of its WebRTC
/// session: much less than the ICE loss (about twenty seconds), the
/// server must therefore have sent it the end of the session.
const CLOSE_TIMEOUT: Duration = Duration::from_secs(5);

/// Test server and its connected admin.
async fn start_with_connected_admin() -> (VoiceServer, Member) {
    let client = Client::new();
    let server = start_with_admin(&client).await;
    let admin = Member::connect_as(&server, client, "chef").await;
    (server, admin)
}

/// Next `voice_left` received.
async fn next_departure(member: &mut Member) -> ServerMessage {
    member
        .expect(|message| matches!(message, ServerMessage::VoiceLeft { .. }))
        .await
}

/// Voice presence seen by a client arriving under this nickname.
async fn presence_seen_by(server: &VoiceServer, nickname: &str) -> usize {
    let newcomer = Member::connect(server, nickname).await;
    newcomer.connection.welcome().server.voice_states.len()
}

/// Deleting an occupied voice channel makes the participants leave: everyone
/// receives `voice_left`, the presence empties and the server closes
/// their WebRTC sessions.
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
        "departures received: {first:?}, {second:?}"
    );

    for speaker in [&mut alice, &mut bob] {
        let me = speaker.member.user_id;
        let own = speaker
            .member
            .expect(|message| matches!(message, ServerMessage::VoiceLeft { user_id, .. } if *user_id == me))
            .await;
        assert_eq!(own, left(me, lobby, deleted));
        // No more seat in voice on the server side…
        let speaking = ClientMessage::SetSpeaking {
            state: SpeakingState::Speaking,
        };
        assert_eq!(
            speaker.member.request(speaking).await,
            Err(ErrorCode::InvalidState)
        );
        // … and the WebRTC session is closed: the client notices it.
        assert!(
            speaker.wait_closed(CLOSE_TIMEOUT).await,
            "WebRTC session of {me} still open"
        );
    }
    assert_eq!(presence_seen_by(&server, "carole").await, 0);
}

/// Kick and ban make them leave voice (F136): the
/// `voice_left` carries its reason and goes before `user_disconnected`, for
/// the witnesses as for the target, who receives it before `disconnected`.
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

/// First message received about the departure of `user`: their `voice_left`, which
/// `user_disconnected` must follow.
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

/// Target side: their own `voice_left`, then `disconnected`.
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

/// F26 end to end: a client in voice sees the bitrate set by an
/// admin on its channel, and sets its encoder to it.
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
        .set_channel_setting(other, SettingValue::Bitrate { bitrate })
        .await
        .unwrap();
    alice
        .run_until(WAIT, |speaker| kbps(speaker) == Some(48))
        .await;
    assert_eq!(kbps(&alice), Some(48));
}

/// F11, F06: the chat of a voice channel is read and written without joining the
/// voice.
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
        unreachable!("filtered by expect");
    };
    assert_eq!(message.channel_id, lobby);
    assert_eq!(message.author_id, alice.user_id);
    assert_eq!(message.content.as_text().unwrap().body(), Some(&body));

    let page = bob.connection.fetch_history(lobby, None).await.unwrap();
    assert_eq!(page.messages, vec![message]);
    assert_eq!(presence_seen_by(&server, "carole").await, 0);
}
