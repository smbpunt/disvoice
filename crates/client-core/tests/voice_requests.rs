//! Typed voice requests (`set_speaking`, `leave_voice`, F25) on a real
//! server, free port.

use std::time::Duration;

use disvoice_client_core::{
    ConnectRequest, Connection, ConnectionError, Identity, KnownServers, ServerAddress, connect,
};
use disvoice_protocol::{
    ChannelId, ClientMessage, ErrorCode, Nickname, ServerMessage, SpeakingState,
};
use disvoice_server::{Config, RunningServer, ServerOptions, start};
use tempfile::TempDir;

/// Settings of a server open to everyone.
const OPEN_DEFAULTS: &str = include_str!("../../server/tests/open_defaults.toml");

const WAIT: Duration = Duration::from_secs(10);

async fn server(data: &TempDir) -> RunningServer {
    let config = Config::from_toml(
        &format!("name = \"Test\"\nmax_users = 10\n\
         [[channels]]\nname = \"salon\"\ntype = \"voice\"\n\
         {OPEN_DEFAULTS}[network]\nbind_address = \"127.0.0.1\"\nwebsocket_port = 0\naudio_port = 0\n"),
    )
    .unwrap();
    start(ServerOptions::new(config, data.path().to_path_buf()))
        .await
        .unwrap()
}

async fn client(server: &RunningServer, nickname: &str) -> (Connection, TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let (identity, _) = Identity::load_or_create(dir.path()).unwrap();
    let addr = server.local_addr();
    let request = ConnectRequest {
        address: ServerAddress::new(&addr.ip().to_string(), addr.port()).unwrap(),
        nickname: Nickname::new(nickname).unwrap(),
        password: None,
    };
    let mut known = KnownServers::load(dir.path()).unwrap();
    let connection = connect(&request, &identity, &mut known).await.unwrap();
    (connection, dir)
}

/// Waits for the next message satisfying `wanted`.
async fn expect(
    connection: &mut Connection,
    wanted: impl Fn(&ServerMessage) -> bool,
) -> ServerMessage {
    tokio::time::timeout(WAIT, async {
        loop {
            let message = connection.next_message().await.unwrap();
            if wanted(&message) {
                return message;
            }
        }
    })
    .await
    .unwrap()
}

fn lobby(connection: &Connection) -> ChannelId {
    connection.welcome().server.channels[0].id
}

#[tokio::test]
async fn speaking_and_leaving_are_broadcast() {
    let data = tempfile::tempdir().unwrap();
    let server = server(&data).await;
    let (mut alice, _alice_dir) = client(&server, "alice").await;
    let (mut bob, _bob_dir) = client(&server, "bob").await;
    let channel_id = lobby(&alice);

    // Outside a voice channel, speaking is refused.
    let refused = alice.set_speaking(SpeakingState::Speaking).await;
    assert!(matches!(
        refused,
        Err(ConnectionError::Rejected(ErrorCode::InvalidState))
    ));

    // Who speaks is told to those present only (F171).
    for member in [&mut bob, &mut alice] {
        member
            .send(ClientMessage::JoinVoice {
                channel_id,
                self_voice: disvoice_protocol::SelfVoice::Open,
            })
            .await
            .unwrap();
    }
    let alice_id = alice.welcome().user_id;
    expect(
        &mut bob,
        |message| matches!(message, ServerMessage::VoiceJoined { user_id, .. } if *user_id == alice_id),
    )
    .await;

    alice.set_speaking(SpeakingState::Speaking).await.unwrap();
    let speaking = expect(&mut bob, |message| {
        matches!(message, ServerMessage::SpeakingChanged { .. })
    })
    .await;
    assert!(matches!(
        speaking,
        ServerMessage::SpeakingChanged { state: SpeakingState::Speaking, channel_id: id, .. } if id == channel_id
    ));
    alice.set_speaking(SpeakingState::Silent).await.unwrap();
    let silent = expect(&mut bob, |message| {
        matches!(message, ServerMessage::SpeakingChanged { .. })
    })
    .await;
    assert!(matches!(
        silent,
        ServerMessage::SpeakingChanged {
            state: SpeakingState::Silent,
            ..
        }
    ));

    alice.leave_voice().await.unwrap();
    let left = expect(&mut bob, |message| {
        matches!(message, ServerMessage::VoiceLeft { .. })
    })
    .await;
    assert!(matches!(left, ServerMessage::VoiceLeft { channel_id: id, .. } if id == channel_id));
}
