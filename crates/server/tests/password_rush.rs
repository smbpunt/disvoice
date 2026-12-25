//! Many clients at once on a server protected by a password: the checks wait
//! for their turn, and every client gets in within its own connection delay.

mod common;
mod raw_common;

use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};

use common::{Client, PASSWORD, config, start_protected_server};
use disvoice_protocol::{
    AuthRequest, ClientMessage, Nickname, PROTOCOL_VERSION, RequestId, ServerMessage,
    ServerPassword, Status, Timestamp,
};
use disvoice_server::{Clock, Config};
use raw_common::{Raw, Received};

/// Clock that jumps by a minute at each reading: the attempts in progress of
/// the other clients, all behind the same address here, are always out of the
/// window of the per-IP limit.
#[derive(Default)]
struct LeapingClock(AtomicI64);

impl Clock for LeapingClock {
    fn now(&self) -> Timestamp {
        Timestamp(self.0.fetch_add(60_000, Ordering::SeqCst))
    }
}

/// 100 clients arrive together, like after a restart of the server: all get
/// in (`Client::connect` gives up after 15 seconds, like the application).
#[tokio::test(flavor = "multi_thread")]
async fn a_hundred_clients_get_in_together() {
    let data = tempfile::tempdir().unwrap();
    let clock = Arc::new(LeapingClock::default());
    let config = Config::from_toml(
        "name = \"Serveur de test\"\nmax_users = 100\ndefault_bitrate_kbps = 64\n\
         [network]\nbind_address = \"127.0.0.1\"\nwebsocket_port = 0\naudio_port = 0\n",
    )
    .expect("valid test configuration");
    let server = start_protected_server(config, data.path(), clock).await;
    let address = server.local_addr();
    let clients: Vec<_> = (0..100)
        .map(|index| {
            tokio::spawn(async move {
                let nickname = format!("membre{index}");
                Client::new()
                    .connect(address, &nickname, Some(PASSWORD))
                    .await
            })
        })
        .collect();
    let mut sessions = Vec::new();
    for client in clients {
        sessions.push(client.await.unwrap().expect("connection"));
    }
    assert_eq!(sessions.len(), 100);
    server.shutdown().await;
}

/// A request sent right behind `auth`, without waiting for `welcome`, is read
/// while the password is checked: it is answered after `welcome`, not lost.
#[tokio::test]
async fn a_request_sent_before_welcome_is_answered() {
    let data = tempfile::tempdir().unwrap();
    let clock = Arc::new(LeapingClock::default());
    let server = start_protected_server(config(""), data.path(), clock).await;
    let client = Client::new();
    let mut raw = Raw::open(server.local_addr()).await;
    let auth = ClientMessage::Auth(AuthRequest {
        protocol_version: PROTOCOL_VERSION,
        public_key: client.identity.public_key(),
        nickname: Nickname::new("pressée").unwrap(),
        password: Some(ServerPassword::new(PASSWORD).unwrap()),
        signature: client.identity.sign_challenge(&raw.challenge),
        status: Status::Online,
    });
    raw.send(1, auth).await;
    raw.send(2, ClientMessage::LeaveVoice).await;
    let mut welcomed = false;
    let answered = loop {
        let Received::Message(message) = raw.receive().await else {
            panic!("connection closed")
        };
        match *message {
            ServerMessage::Welcome(_) => welcomed = true,
            ServerMessage::Ack { request_id } => break request_id,
            ServerMessage::Error {
                request_id: Some(request_id),
                ..
            } => break request_id,
            _ => {}
        }
    };
    assert!(welcomed, "welcome first");
    assert_eq!(answered, RequestId(2));
    server.shutdown().await;
}
