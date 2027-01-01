//! `list_users` against a real server (F313), over the real connection
//! of the MCP and the bot: four connected, one of them invisible (absent),
//! one with a picture, tagline and links, one without anything. The
//! picture is sent the way a client does: the MCP itself never sends nor
//! downloads a file.

use std::sync::Arc;
use std::time::Duration;

use disvoice_protocol::{
    AvatarFormat, AvatarPixels, BeginUpload, ClientMessage, FileName, FileRequest, FileSize,
    LinkHandle, LinkSite, Nickname, ProfileLink, ProfileLinks, ProfileRequest, RequestId,
    ServerMessage, Status, Tagline, UploadContent, UploadId, UploadSpec, UploadTarget, UserId,
};
use disvoice_server::{Config, RunningServer, ServerOptions, start};
use serde_json::json;
use tempfile::TempDir;

use super::{ManagerLink, call_tool};
use crate::address::ServerAddress;
use crate::connection::{ConnectRequest, Connection, connect};
use crate::files::transfer::{Content, FileTransport as _, HttpTransport, Progress, UploadPart};
use crate::identity::Identity;
use crate::known_servers::KnownServers;
use crate::servers::files::SessionHold;
use crate::servers::{FileAccess, ManagerOptions, ServerId, ServerManager};

/// Settings of a server open to everyone.
const OPEN_DEFAULTS: &str = include_str!("../../../server/tests/open_defaults.toml");

const WAIT: Duration = Duration::from_secs(10);

/// A file that starts like a PNG.
const PICTURE: usize = 2_000;

fn address(server: &RunningServer) -> ServerAddress {
    ServerAddress::new("127.0.0.1", server.local_addr().port()).unwrap()
}

fn request(server: &RunningServer, nickname: &str) -> ConnectRequest {
    ConnectRequest {
        address: address(server),
        nickname: Nickname::new(nickname).unwrap(),
        password: None,
    }
}

/// A member connected with a fresh identity.
async fn member(server: &RunningServer, nickname: &str) -> Connection {
    let dir = tempfile::tempdir().unwrap();
    let identity = Identity::generate().unwrap();
    let mut known = KnownServers::load(dir.path()).unwrap();
    connect(&request(server, nickname), &identity, &mut known)
        .await
        .unwrap()
}

/// Sends `message` and reads until its `ack`; the messages before it.
async fn ask(connection: &mut Connection, message: ClientMessage) -> Vec<ServerMessage> {
    let id: RequestId = connection.send(message).await.unwrap();
    let mut before = Vec::new();
    loop {
        let message = tokio::time::timeout(WAIT, connection.next_message())
            .await
            .unwrap()
            .unwrap();
        match message {
            ServerMessage::Ack { request_id } if request_id == id => return before,
            ServerMessage::Error {
                request_id: Some(request_id),
                error,
            } if request_id == id => panic!("refused: {error:?}"),
            other => before.push(other),
        }
    }
}

/// `begin_upload` of a picture, its `PUT`, then `set_avatar`.
async fn set_picture(connection: &mut Connection, server: &RunningServer) {
    let spec = UploadSpec {
        name: FileName::new("moi.png").unwrap(),
        size: FileSize::new(PICTURE as u64).unwrap(),
        content: UploadContent::Avatar {
            format: AvatarFormat::Png,
            side: AvatarPixels::new(256).unwrap(),
        },
    };
    let begin = BeginUpload::new(UploadTarget::Avatar, spec).unwrap();
    let mut seen = ask(
        connection,
        ClientMessage::Files(FileRequest::BeginUpload(begin)),
    )
    .await;
    let upload_id = loop {
        let ready = seen.iter().find_map(|message| match message {
            ServerMessage::UploadReady { upload_id, .. } => Some(*upload_id),
            _ => None,
        });
        if let Some(found) = ready {
            break found;
        }
        seen = vec![connection.next_message().await.unwrap()];
    };
    put_picture(connection, server, upload_id).await;
    let request = ProfileRequest::SetAvatar { upload_id };
    ask(connection, ClientMessage::Profile(request)).await;
}

async fn put_picture(connection: &Connection, server: &RunningServer, upload_id: UploadId) {
    let mut bytes = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
    bytes.resize(PICTURE, 7);
    let hold = SessionHold::new();
    let access = FileAccess {
        address: address(server),
        fingerprint: connection.certificate_fingerprint(),
        token: connection.welcome().file_token,
        life: hold.life(),
    };
    HttpTransport::default()
        .upload(
            access,
            UploadPart::File(upload_id),
            Content::Memory(bytes.into()),
            Progress::default(),
        )
        .await
        .unwrap();
}

/// Reads the manager's events until `done` holds on the state of `id`.
async fn wait_state(
    manager: &mut ServerManager,
    id: ServerId,
    done: impl Fn(&[disvoice_protocol::OnlineUser]) -> bool,
) {
    let deadline = tokio::time::Instant::now() + WAIT;
    while !manager.state(id).is_some_and(|state| done(state.users())) {
        tokio::time::timeout_at(deadline, manager.next_event())
            .await
            .expect("state expected")
            .unwrap();
    }
}

fn online(users: &[disvoice_protocol::OnlineUser], user: UserId) -> bool {
    users.iter().any(|known| known.user_id == user)
}

/// Server whose only admin is the identity of the MCP.
async fn server(data: &TempDir, admin: &Identity) -> RunningServer {
    let config = Config::from_toml(&format!(
        "name = \"Test\"\nmax_users = 10\nadmins = [\"{}\"]\n\
         [[channels]]\nname = \"accueil\"\ntype = \"text\"\n\
         {OPEN_DEFAULTS}[network]\nbind_address = \"127.0.0.1\"\nwebsocket_port = 0\naudio_port = 0\n",
        admin.public_key().to_hex()
    ))
    .unwrap();
    start(ServerOptions::new(config, data.path().to_path_buf()))
        .await
        .unwrap()
}

/// Alice gives herself a tagline, a link and a picture.
async fn fill_alice(alice: &mut Connection, server: &RunningServer) {
    let tagline = Some(Tagline::new("Toujours en vocal").unwrap());
    let request = ProfileRequest::SetTagline { tagline };
    ask(alice, ClientMessage::Profile(request)).await;
    let links = ProfileLinks::new(vec![ProfileLink {
        site: LinkSite::Github,
        handle: LinkHandle::new("alice.dev").unwrap(),
    }])
    .unwrap();
    let request = ProfileRequest::SetLinks { links };
    ask(alice, ClientMessage::Profile(request)).await;
    set_picture(alice, server).await;
}

/// F313, F286: four connected, Carol invisible: she is not listed, and
/// each listed user comes with their profile.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn list_users_gives_the_profiles_of_the_visible_connected() {
    let data = tempfile::tempdir().unwrap();
    let mcp = Arc::new(Identity::generate().unwrap());
    let server = server(&data, &mcp).await;
    let mut alice = member(&server, "alice").await;
    fill_alice(&mut alice, &server).await;
    let bob = member(&server, "bob").await;
    let mut carol = member(&server, "carol").await;
    let (alice_id, bob_id) = (alice.welcome().user_id, bob.welcome().user_id);
    let carol_id = carol.welcome().user_id;

    let known_dir = tempfile::tempdir().unwrap();
    let known = KnownServers::load(known_dir.path()).unwrap();
    let (mut manager, _voice) = ServerManager::new(mcp.clone(), known, ManagerOptions::default());
    let id = manager.add_server(request(&server, "mcp")).unwrap();
    wait_state(&mut manager, id, |users| {
        [alice_id, bob_id, carol_id]
            .iter()
            .all(|user| online(users, *user))
    })
    .await;
    let status = ProfileRequest::SetStatus {
        status: Status::Invisible,
    };
    ask(&mut carol, ClientMessage::Profile(status)).await;
    wait_state(&mut manager, id, |users| !online(users, carol_id)).await;

    let mut link = ManagerLink::new(&mut manager, id, mcp.public_key());
    let reply = tokio::time::timeout(WAIT, call_tool(&mut link, "list_users", json!({})))
        .await
        .unwrap();
    let text = reply.text();
    assert!(!reply.is_refused(), "{text}");
    assert!(text.starts_with("3 utilisateur(s)"), "{text}");
    assert!(!text.contains("carol"), "the invisible is absent: {text}");
    assert!(!text.contains(&format!("user_id {carol_id} ")), "{text}");
    let alice_lines = format!(
        "- user_id {alice_id} : « alice » (membre)\n  statut : en ligne ; photo : oui ; \
         membre depuis le "
    );
    assert!(text.contains(&alice_lines), "{text}");
    assert!(
        text.contains("  accroche : « Toujours en vocal »\n  liens : GitHub « alice.dev »\n"),
        "{text}"
    );
    let bob_lines =
        format!("- user_id {bob_id} : « bob » (membre)\n  statut : en ligne ; photo : non ; ");
    assert!(text.contains(&bob_lines), "{text}");
    assert!(text.contains("« mcp » (admin, cette session)"), "{text}");
    assert!(text.contains(" ; 0 message\n  accroche : aucune\n  liens : aucun\n"));
    drop(link);
    manager.shutdown().await;
    server.shutdown().await;
}
