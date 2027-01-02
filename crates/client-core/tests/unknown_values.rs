//! T289, F622: a value read as `Unknown` has no written form. Asked to send
//! one, the manager refuses before the connection, which stays open.

#[path = "../../server/tests/common/open.rs"]
mod open_server;
mod other_version;
#[path = "../../server/tests/raw_common/mod.rs"]
mod raw_common;
mod relay;

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use disvoice_client_core::{
    ConnectRequest, Identity, KnownServers, ManagerOptions, RequestError, ServerAddress,
    ServerEventKind, ServerId, ServerManager,
};
use disvoice_protocol::{
    ClientMessage, DirectPolicy, DirectRequest, HistoryMode, Nickname, PlaybackAction,
    PlaybackEntryId, PlaybackRequest, PlaybackSpeed, Retention, RoleColor, RoleId, RoleName,
    RoleRequest, SelfVoice, SettingValue, SettingsRequest, SettingsScope, ShareAudio, ShareSource,
    Status,
};
use disvoice_server::{Config, RunningServer, ServerOptions};
use relay::{Relay, same};

const WAIT: Duration = Duration::from_secs(30);

/// Settings of a server open to everyone.
const OPEN_DEFAULTS: &str = include_str!("../../server/tests/open_defaults.toml");

async fn server(data: &Path) -> RunningServer {
    let config = Config::from_toml(&format!(
        "name = \"F\"\nmax_users = 10\n{OPEN_DEFAULTS}[network]\n\
         bind_address = \"127.0.0.1\"\nwebsocket_port = 0\naudio_port = 0\n\
         [[channels]]\nname = \"accueil\"\ntype = \"text\"\n"
    ));
    let options = ServerOptions::new(config.unwrap(), data.to_path_buf());
    open_server::start(options).await.unwrap()
}

/// Every request whose value can have been read as `Unknown`.
fn unknown_values() -> Vec<ClientMessage> {
    let role_id = RoleId::new(4).unwrap();
    let color = RoleColor::Unknown;
    let set = |value| {
        ClientMessage::Settings(SettingsRequest::SetSetting {
            scope: SettingsScope::Server,
            value,
            confirmed: None,
        })
    };
    vec![
        ClientMessage::Roles(RoleRequest::CreateRole {
            name: RoleName::new("Ami").unwrap(),
            color,
            parent_id: role_id,
        }),
        ClientMessage::Roles(RoleRequest::SetRoleColor { role_id, color }),
        set(SettingValue::History {
            history: HistoryMode::Unknown,
        }),
        set(SettingValue::KeepFiles {
            keep_files: Retention::Unknown,
        }),
        set(SettingValue::KeepMessages {
            keep_messages: Retention::Unknown,
        }),
        ClientMessage::StartShare {
            source: ShareSource::Unknown,
            audio: ShareAudio::Silent,
        },
        ClientMessage::Direct(DirectRequest::SetDirectPolicy {
            policy: DirectPolicy::Unknown,
        }),
        ClientMessage::Playback(PlaybackRequest::ControlPlayback {
            entry_id: PlaybackEntryId::new(1).unwrap(),
            action: PlaybackAction::SetSpeed {
                speed: PlaybackSpeed::Unknown,
            },
        }),
    ]
}

/// Reads the events until the session is open.
async fn synchronized(manager: &mut ServerManager) -> ServerId {
    let reading = async {
        loop {
            let event = manager.next_event().await.unwrap();
            if matches!(event.kind, ServerEventKind::Synchronized) {
                return event.server;
            }
        }
    };
    tokio::time::timeout(WAIT, reading).await.unwrap()
}

/// No `Unknown` leaves, whatever asks for it, and nothing is cut: the next
/// request is the first frame after `auth`, on the first connection.
#[tokio::test]
async fn no_unknown_value_is_ever_written() {
    let data = tempfile::tempdir().unwrap();
    let server = server(data.path()).await;
    let sent = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&sent);
    let counted = move |frame: &str| {
        counter.fetch_add(1, Ordering::SeqCst);
        same(frame)
    };
    let port = server.local_addr().port();
    let relay = Relay::start((data.path(), port), same, counted).await;
    let dir = tempfile::tempdir().unwrap();
    let (identity, _) = Identity::load_or_create(dir.path()).unwrap();
    let known = KnownServers::load(dir.path()).unwrap();
    let options = ManagerOptions::default();
    let (mut manager, _voice) = ServerManager::new(Arc::new(identity), known, options);
    let request = ConnectRequest {
        address: ServerAddress::new("127.0.0.1", relay.port).unwrap(),
        nickname: Nickname::new("alice").unwrap(),
        password: None,
    };
    manager.add_server(request).unwrap();
    let id = synchronized(&mut manager).await;
    for message in unknown_values() {
        let refused = manager.request(id, message.clone()).await;
        assert_eq!(refused, Err(RequestError::UnknownValue), "{message:?}");
    }
    manager.set_status(Status::Unknown);
    manager.set_self_voice(SelfVoice::Unknown);
    let policy = DirectPolicy::Nobody;
    let valid = ClientMessage::Direct(DirectRequest::SetDirectPolicy { policy });
    assert_eq!(manager.request(id, valid).await, Ok(()));
    assert_eq!(sent.load(Ordering::SeqCst), 2, "`auth`, then the valid one");
    assert_eq!(relay.connections(), 1);
    manager.shutdown().await;
    server.shutdown().await;
}
