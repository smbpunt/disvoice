//! A manager against a real server: events read under cancellation, the
//! fingerprint written before the end, the status caught up once
//! connected, the end of a session.

use std::sync::Arc;
use std::time::Duration;

use disvoice_protocol::{
    ChannelId, Nickname, SelfVoice, ServerMessage, ServerMute, SpeakingState, Status, UserId,
    VoiceJoinReason,
};
use disvoice_server::{Config, RunningServer, ServerOptions};
use tempfile::TempDir;

use super::{ConnectionStatus, ManagerOptions, ServerEventKind, ServerManager};
use crate::address::ServerAddress;
use crate::connection::ConnectRequest;
use crate::identity::Identity;
use crate::known_servers::KnownServers;
use crate::test_gate::Gate;
use crate::test_observer::{Observer, Seen};

/// Settings of a server open to everyone.
const OPEN_DEFAULTS: &str = include_str!("../../../server/tests/open_defaults.toml");

const WAIT: Duration = Duration::from_secs(30);

async fn server(data: &TempDir) -> RunningServer {
    let config = Config::from_toml(
        &format!("name = \"F\"\nmax_users = 10\n\
         {OPEN_DEFAULTS}[network]\nbind_address = \"127.0.0.1\"\nwebsocket_port = 0\naudio_port = 0\n\
         [[channels]]\nname = \"accueil\"\ntype = \"text\"\n"),
    )
    .unwrap();
    crate::open_server::start(ServerOptions::new(config, data.path().to_path_buf()))
        .await
        .unwrap()
}

/// Alice's manager, on her own data folder.
fn alice() -> (ServerManager, TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let (identity, _) = Identity::load_or_create(dir.path()).unwrap();
    let known = KnownServers::load(dir.path()).unwrap();
    let (manager, _voice) =
        ServerManager::new(Arc::new(identity), known, ManagerOptions::default());
    (manager, dir)
}

fn request(port: u16) -> ConnectRequest {
    ConnectRequest {
        address: ServerAddress::new("127.0.0.1", port).unwrap(),
        nickname: Nickname::new("alice").unwrap(),
        password: None,
    }
}

/// Reads the events until the session is synchronized, giving up the
/// wait every millisecond as an engine woken by something else would.
async fn synchronized(manager: &mut ServerManager) {
    let reading = async {
        loop {
            tokio::select! {
                Some(event) = manager.next_event() => {
                    if matches!(event.kind, ServerEventKind::Synchronized) {
                        return;
                    }
                }
                () = tokio::time::sleep(Duration::from_millis(1)) => {}
            }
        }
    };
    tokio::time::timeout(WAIT, reading)
        .await
        .expect("synchronized");
}

/// A first `welcome` pins the fingerprint: the event is not lost when
/// the wait is cancelled meanwhile, and the file has the fingerprint once
/// the manager is shut down.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_first_welcome_survives_a_cancelled_wait_and_is_written() {
    let data = tempfile::tempdir().unwrap();
    let server = server(&data).await;
    let (mut manager, dir) = alice();
    let port = server.local_addr().port();
    manager.add_server(request(port)).unwrap();
    synchronized(&mut manager).await;
    manager.shutdown().await;
    let known = KnownServers::load(dir.path()).unwrap();
    let address = ServerAddress::new("127.0.0.1", port).unwrap();
    assert!(known.pinned(&address).is_some());
    server.shutdown().await;
}

/// F287: a status chosen while the connection is under way, after its
/// `auth` was written, is sent once the session is open; the next change
/// follows it alone.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_status_changed_while_connecting_is_caught_up() {
    let data = tempfile::tempdir().unwrap();
    let server = server(&data).await;
    let mut gate = Gate::start(server.local_addr(), false).await;
    let mut observer = Observer::connect(&server, "alice").await;
    let (mut manager, _dir) = alice();
    manager.add_server(request(gate.port())).unwrap();
    gate.accepted(1).await;
    manager.set_status(Status::DoNotDisturb);
    gate.open();
    synchronized(&mut manager).await;
    assert_eq!(observer.next().await, Seen::Connected(Status::Online));
    assert_eq!(observer.next().await, Seen::Changed(Status::DoNotDisturb));
    manager.set_status(Status::Away);
    assert_eq!(observer.next().await, Seen::Changed(Status::Away));
    manager.shutdown().await;
    server.shutdown().await;
}

/// F171: the state stays shown during a reconnection; whoever was speaking
/// when the connection was lost no longer does, since nobody would tell
/// their silence.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn nobody_speaks_any_more_once_the_connection_is_lost() {
    let data = tempfile::tempdir().unwrap();
    let server = server(&data).await;
    let (mut manager, _dir) = alice();
    let id = manager
        .add_server(request(server.local_addr().port()))
        .unwrap();
    synchronized(&mut manager).await;
    let state = manager
        .servers
        .get_mut(&id)
        .and_then(|entry| entry.state.as_mut())
        .unwrap();
    let me = UserId::new(1).unwrap();
    let channel_id = ChannelId::new(1).unwrap();
    state.apply(&ServerMessage::VoiceJoined {
        user_id: me,
        channel_id,
        server_mute: ServerMute::Unmuted,
        self_voice: SelfVoice::Open,
        speech: disvoice_protocol::SpeechRight::Allowed,
        reason: VoiceJoinReason::Joined,
    });
    state.apply(&ServerMessage::SpeakingChanged {
        user_id: me,
        channel_id,
        state: SpeakingState::Speaking,
    });
    assert!(state.is_speaking(me));
    server.shutdown().await;
    let lost = async {
        while matches!(
            manager.status(id),
            Some(ConnectionStatus::Connecting | ConnectionStatus::Connected)
        ) {
            manager.next_event().await;
        }
    };
    tokio::time::timeout(WAIT, lost).await.expect("lost");
    let state = manager.state(id).expect("kept during the reconnection");
    assert!(!state.is_speaking(me));
    manager.shutdown().await;
}
