//! Who is told that someone speaks, on a real server (F171, F181, F440): those
//! present in the voice channel, whoever arrives in the middle of a sentence,
//! and nobody else, admins included.

mod common;
mod voice_common;

use common::Client;
use disvoice_protocol::{
    ChannelId, ClientMessage, Role, ServerMessage, SpeakingState, Status, UserId,
};
use voice_common::{Member, Speaker, VoiceServer, join, start_with_admin};

fn speaking(state: SpeakingState) -> ClientMessage {
    ClientMessage::SetSpeaking { state }
}

fn changed(user_id: UserId, channel_id: ChannelId, state: SpeakingState) -> ServerMessage {
    ServerMessage::SpeakingChanged {
        user_id,
        channel_id,
        state,
    }
}

fn is_speaking(message: &ServerMessage) -> bool {
    matches!(message, ServerMessage::SpeakingChanged { .. })
}

/// Messages received by `member` until `last`, included.
async fn until(member: &mut Member, last: impl Fn(&ServerMessage) -> bool) -> Vec<ServerMessage> {
    let mut received = Vec::new();
    loop {
        let message = member.expect(|_| true).await;
        let done = last(&message);
        received.push(message);
        if done {
            return received;
        }
    }
}

/// Everything `member` received so far: the server answers its requests in
/// order.
async fn so_far(member: &mut Member) -> Vec<ServerMessage> {
    let status = ClientMessage::Profile(disvoice_protocol::ProfileRequest::SetStatus {
        status: Status::Online,
    });
    let id = member.connection.send(status).await.unwrap();
    until(
        member,
        |message| matches!(message, ServerMessage::Ack { request_id } if *request_id == id),
    )
    .await
}

/// `alice`, member, speaks in the lobby.
async fn alice_speaks(server: &VoiceServer) -> Member {
    let mut alice = Member::connect(server, "alice").await;
    alice.request(join(server.lobby)).await.unwrap();
    let start = speaking(SpeakingState::Speaking);
    alice.request(start).await.unwrap();
    alice
}

/// F171, F440: outside the channel, in another one or in none, nothing is
/// told, even to an admin; they all see who comes and goes.
#[tokio::test]
async fn a_session_outside_the_channel_is_told_nothing() {
    let client = Client::new();
    let server = start_with_admin(&client).await;
    let mut chief = Member::connect_as(&server, client, "chef").await;
    let mut elsewhere = Member::connect(&server, "ailleurs").await;
    let mut watcher = Member::connect(&server, "temoin").await;
    elsewhere.request(join(server.other)).await.unwrap();
    let mut alice = alice_speaks(&server).await;
    for state in [SpeakingState::Silent, SpeakingState::Speaking] {
        alice.request(speaking(state)).await.unwrap();
    }
    alice.request(ClientMessage::LeaveVoice).await.unwrap();
    let alice_left = |message: &ServerMessage| matches!(message, ServerMessage::VoiceLeft { user_id, .. } if *user_id == alice.user_id);
    for outside in [&mut chief, &mut elsewhere, &mut watcher] {
        let received = until(outside, alice_left).await;
        let arrived = received.iter().any(|message| {
            matches!(message, ServerMessage::VoiceJoined { user_id, .. } if *user_id == alice.user_id)
        });
        assert!(arrived, "{received:?}");
        assert!(!received.iter().any(is_speaking), "{received:?}");
    }
    // Whoever connects sees who is there, not who speaks.
    alice.request(join(server.lobby)).await.unwrap();
    let start = speaking(SpeakingState::Speaking);
    alice.request(start).await.unwrap();
    let mut late = Member::connect(&server, "carole").await;
    assert_eq!(late.connection.welcome().server.voice_states.len(), 2);
    assert!(!so_far(&mut late).await.iter().any(is_speaking));
}

/// F171: arriving in the middle of a sentence, one learns who speaks right
/// after one's own `voice_joined`; gone before its end, one is told no more.
#[tokio::test]
async fn an_arrival_and_a_departure_in_the_middle_of_a_sentence() {
    let server = start_with_admin(&Client::new()).await;
    let lobby = server.lobby;
    let mut alice = alice_speaks(&server).await;
    let mut bob = Member::connect(&server, "bob").await;
    let bob_id = bob.user_id;
    bob.connection.send(join(lobby)).await.unwrap();
    let received = until(&mut bob, is_speaking).await;
    let joined = received.iter().any(|message| {
        matches!(message, ServerMessage::VoiceJoined { user_id, .. } if *user_id == bob_id)
    });
    assert!(joined, "{received:?}");
    let speaks = changed(alice.user_id, lobby, SpeakingState::Speaking);
    assert_eq!(received.last(), Some(&speaks));

    bob.request(ClientMessage::LeaveVoice).await.unwrap();
    for state in [SpeakingState::Silent, SpeakingState::Speaking] {
        alice.request(speaking(state)).await.unwrap();
    }
    assert!(!so_far(&mut bob).await.iter().any(is_speaking));
}

/// F171: after `view_refreshed`, that says who is there but not who speaks,
/// those present are told again.
#[tokio::test]
async fn who_speaks_is_told_again_after_a_refreshed_view() {
    let client = Client::new();
    let server = start_with_admin(&client).await;
    let mut chief = Member::connect_as(&server, client, "chef").await;
    let alice = alice_speaks(&server).await;
    let mut bob = Member::connect(&server, "bob").await;
    bob.request(join(server.lobby)).await.unwrap();
    so_far(&mut bob).await;
    let promote = ClientMessage::SetRole {
        user_id: bob.user_id,
        role: Role::Admin,
    };
    chief.request(promote).await.unwrap();
    bob.expect(|message| matches!(message, ServerMessage::ViewRefreshed { .. }))
        .await;
    let speaks = changed(alice.user_id, server.lobby, SpeakingState::Speaking);
    assert_eq!(bob.expect(is_speaking).await, speaks);
}

/// F286, F171: an invisible member who speaks is told to those present, who
/// see them; outside, nothing of it betrays more than their presence.
#[tokio::test]
async fn an_invisible_speaker_is_told_to_those_present_only() {
    let server = start_with_admin(&Client::new()).await;
    let mut watcher = Member::connect(&server, "temoin").await;
    let mut bob = Member::connect(&server, "bob").await;
    bob.request(join(server.lobby)).await.unwrap();
    let mut alice = Member::connect(&server, "alice").await;
    let hide = ClientMessage::Profile(disvoice_protocol::ProfileRequest::SetStatus {
        status: Status::Invisible,
    });
    alice.request(hide).await.unwrap();
    alice.request(join(server.lobby)).await.unwrap();
    let start = speaking(SpeakingState::Speaking);
    alice.request(start).await.unwrap();
    let speaks = changed(alice.user_id, server.lobby, SpeakingState::Speaking);
    assert_eq!(bob.expect(is_speaking).await, speaks);
    alice.request(ClientMessage::LeaveVoice).await.unwrap();
    let gone = ServerMessage::UserDisconnected {
        user_id: alice.user_id,
    };
    // Hidden once, then once more after the departure.
    let mut received = until(&mut watcher, |message| *message == gone).await;
    received.extend(until(&mut watcher, |message| *message == gone).await);
    assert!(!received.iter().any(is_speaking), "{received:?}");
}

/// F171: a lost audio link ends the sentence, though the member stays in the
/// channel: no ring stays lit on someone nobody hears.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_sentence_ends_with_the_audio_link() {
    let server = start_with_admin(&Client::new()).await;
    let lobby = server.lobby;
    let mut bob = Member::connect(&server, "bob").await;
    bob.request(join(lobby)).await.unwrap();
    let mut alice = Speaker::join(&server, "alice", lobby).await;
    alice.settle().await;
    let Speaker {
        member: mut alice,
        session,
        ..
    } = alice;
    let start = speaking(SpeakingState::Speaking);
    alice.request(start).await.unwrap();
    let speaks = changed(alice.user_id, lobby, SpeakingState::Speaking);
    assert_eq!(bob.expect(is_speaking).await, speaks);
    session.close().await;
    let received = until(&mut bob, is_speaking).await;
    let left = |message: &ServerMessage| matches!(message, ServerMessage::VoiceLeft { .. });
    assert!(!received.iter().any(left), "alice stays in the channel");
    let silent = changed(alice.user_id, lobby, SpeakingState::Silent);
    assert_eq!(received.last(), Some(&silent));
}
