//! Every tool against a real server filled with conversations (F330,
//! F371), over the real connection of the MCP and the bot: a direct
//! message with a text and a file, a named group, a direct message written
//! to the tool's own identity. No reply of any tool holds a text, a file
//! name, a group name or a participant; the storage gives the totals and
//! the purge removes what its plan announced, refused without
//! `allow_deletions`.

use std::sync::Arc;
use std::time::Duration;

use crate::open_server::start;
use disvoice_protocol::{
    AvatarFormat, AvatarPixels, BeginUpload, ChannelId, ClientMessage, ConversationName,
    DirectEvent, DirectRequest, FileName, FileRequest, FileSize, GroupInvitees, MessageBody,
    Nickname, OutgoingContent, RequestId, ServerMessage, Timestamp, UploadContent, UploadId,
    UploadIds, UploadSpec, UploadTarget, UserId,
};
use disvoice_server::{Config, ManualClock, RunningServer, ServerOptions};
use serde_json::{Value, json};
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
const DAY_SECONDS: i64 = 24 * 60 * 60;

/// What the conversations hold; none of it may reach a tool's reply.
const SECRETS: [&str; 8] = [
    "texte-confidentiel",
    "fichier-confidentiel",
    "groupe-confidentiel",
    "message-de-groupe",
    "ecrit-a-l-outil",
    "plume",
    "zephyr",
    "quartz",
];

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

/// `identity` connected as `nickname`; a fresh one when `None`.
async fn member(server: &RunningServer, nickname: &str, identity: Option<&Identity>) -> Connection {
    let dir = tempfile::tempdir().unwrap();
    let mut known = KnownServers::load(dir.path()).unwrap();
    let fresh = Identity::generate().unwrap();
    let identity = identity.unwrap_or(&fresh);
    connect(&request(server, nickname), identity, &mut known)
        .await
        .unwrap()
}

/// Sends `message`, then reads until its `ack` and a message `pick`
/// recognises, in either order.
async fn ask_for<T>(
    connection: &mut Connection,
    message: ClientMessage,
    mut pick: impl FnMut(&ServerMessage) -> Option<T>,
) -> T {
    let id: RequestId = connection.send(message).await.unwrap();
    let (mut acked, mut found) = (false, None);
    while !acked || found.is_none() {
        let message = tokio::time::timeout(WAIT, connection.next_message())
            .await
            .unwrap()
            .unwrap();
        match &message {
            ServerMessage::Ack { request_id } if *request_id == id => acked = true,
            ServerMessage::Error {
                request_id: Some(request_id),
                error,
            } if *request_id == id => panic!("refused: {error:?}"),
            _ => found = found.or_else(|| pick(&message)),
        }
    }
    found.unwrap()
}

/// A request of protocol 9 that answers with a conversation: its place.
async fn conversation(connection: &mut Connection, request: DirectRequest) -> ChannelId {
    ask_for(
        connection,
        ClientMessage::Direct(request),
        |message| match message {
            ServerMessage::Direct(DirectEvent::Conversation { conversation, .. }) => {
                Some(conversation.parts().channel_id)
            }
            _ => None,
        },
    )
    .await
}

/// Posts `text` in `place` and waits for its echo.
async fn say(connection: &mut Connection, place: ChannelId, content: OutgoingContent) {
    let message = ClientMessage::SendMessage {
        channel_id: place,
        content,
        reply_to: None,
    };
    ask_for(connection, message, |message| {
        matches!(message, ServerMessage::MessageCreated { message } if message.channel_id == place)
            .then_some(())
    })
    .await;
}

fn text(body: &str) -> OutgoingContent {
    OutgoingContent::text(MessageBody::new(body).unwrap())
}

/// `begin_upload` of `bytes` for `target`, then its `PUT`, the way a
/// client does.
async fn upload(
    connection: &mut Connection,
    server: &RunningServer,
    target: UploadTarget,
    spec: UploadSpec,
    bytes: Vec<u8>,
) -> UploadId {
    let begin = BeginUpload::new(target, spec).unwrap();
    let begin = ClientMessage::Files(FileRequest::BeginUpload(begin));
    let upload_id = ask_for(connection, begin, |message| match message {
        ServerMessage::UploadReady { upload_id, .. } => Some(*upload_id),
        _ => None,
    })
    .await;
    let hold = SessionHold::new();
    let access = FileAccess {
        address: address(server),
        fingerprint: connection.certificate_fingerprint(),
        token: connection.welcome().file_token,
        life: hold.life(),
    };
    let content = Content::Memory(bytes.into());
    let sent = HttpTransport::default().upload(
        access,
        UploadPart::File(upload_id),
        content,
        Progress::default(),
    );
    sent.await.unwrap();
    upload_id
}

/// Sends the file « fichier-confidentiel.txt » (20 bytes) in `place`.
async fn send_file(connection: &mut Connection, server: &RunningServer, place: ChannelId) {
    let bytes = b"contenu-confidentiel".to_vec();
    let spec = UploadSpec {
        name: FileName::new("fichier-confidentiel.txt").unwrap(),
        size: FileSize::new(bytes.len() as u64).unwrap(),
        content: UploadContent::File,
    };
    let target = UploadTarget::Channel { channel_id: place };
    let upload_id = upload(connection, server, target, spec, bytes).await;
    let ids = UploadIds::new(vec![upload_id]).unwrap();
    say(connection, place, OutgoingContent::new(None, ids).unwrap()).await;
}

/// An admin gives the server a picture of 2,000 bytes.
async fn set_server_photo(server: &RunningServer, admin: &Identity) {
    let mut connection = member(server, "photographe", Some(admin)).await;
    let mut bytes = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
    bytes.resize(2_000, 7);
    let spec = UploadSpec {
        name: FileName::new("photo.png").unwrap(),
        size: FileSize::new(2_000).unwrap(),
        content: UploadContent::Avatar {
            format: AvatarFormat::Png,
            side: AvatarPixels::new(256).unwrap(),
        },
    };
    let target = UploadTarget::ServerPhoto;
    let upload_id = upload(&mut connection, server, target, spec, bytes).await;
    let set = ClientMessage::Direct(DirectRequest::SetServerPhoto { upload_id });
    ask_for(&mut connection, set, |message| {
        matches!(
            message,
            ServerMessage::Direct(DirectEvent::ServerPhotoChanged { .. })
        )
        .then_some(())
    })
    .await;
}

/// Plume writes to Zephyr (a text and a file), to the tool, and in a
/// group named with Zephyr and Quartz; then all three leave.
async fn fill(server: &RunningServer, tool: UserId) -> [UserId; 3] {
    let mut plume = member(server, "plume", None).await;
    let zephyr = member(server, "zephyr", None).await;
    let quartz = member(server, "quartz", None).await;
    let ids = [&plume, &zephyr, &quartz].map(|member| member.welcome().user_id);
    let direct = DirectRequest::OpenDirect { user_id: ids[1] };
    let place = conversation(&mut plume, direct).await;
    say(&mut plume, place, text("texte-confidentiel")).await;
    send_file(&mut plume, server, place).await;
    let to_tool = DirectRequest::OpenDirect { user_id: tool };
    let place = conversation(&mut plume, to_tool).await;
    say(&mut plume, place, text("ecrit-a-l-outil")).await;
    let group = DirectRequest::CreateGroup {
        user_ids: GroupInvitees::new(vec![ids[1], ids[2]]).unwrap(),
        name: Some(ConversationName::new("groupe-confidentiel").unwrap()),
    };
    let place = conversation(&mut plume, group).await;
    say(&mut plume, place, text("message-de-groupe")).await;
    ids
}

/// Server whose admins are the tool and the photographer.
async fn server(data: &TempDir, admins: [&Identity; 2]) -> (RunningServer, Arc<ManualClock>) {
    let config = Config::from_toml(&format!(
        "name = \"Test\"\nmax_users = 10\n\
         admins = [\"{}\", \"{}\"]\n\
         [[channels]]\nname = \"accueil\"\ntype = \"text\"\n\
         {OPEN_DEFAULTS}[network]\nbind_address = \"127.0.0.1\"\nwebsocket_port = 0\naudio_port = 0\n",
        admins[0].public_key().to_hex(),
        admins[1].public_key().to_hex()
    ))
    .unwrap();
    let clock = Arc::new(ManualClock::new(Timestamp(1_795_804_200_000)));
    let options = ServerOptions {
        clock: clock.clone(),
        ..ServerOptions::new(config, data.path().to_path_buf())
    };
    (start(options).await.unwrap(), clock)
}

/// Reads the manager's events until `done` holds on the state of `id`.
async fn wait_users(manager: &mut ServerManager, id: ServerId, done: impl Fn(&[UserId]) -> bool) {
    let deadline = tokio::time::Instant::now() + WAIT;
    loop {
        if let Some(state) = manager.state(id) {
            let users: Vec<UserId> = state.users().iter().map(|user| user.user_id).collect();
            if done(&users) {
                return;
            }
        }
        tokio::time::timeout_at(deadline, manager.next_event())
            .await
            .expect("state expected")
            .unwrap();
    }
}

/// Every reply of the tools, checked by the caller.
struct Replies(Vec<String>);

impl Replies {
    async fn call(&mut self, link: &mut ManagerLink<'_>, name: &str, arguments: Value) -> String {
        let reply = tokio::time::timeout(WAIT, call_tool(link, name, arguments))
            .await
            .unwrap();
        let text = reply.text().to_owned();
        self.0.push(text.clone());
        text
    }
}

/// The storage tools: totals, then the purge planned, refused, done.
async fn storage_and_purge(replies: &mut Replies, link: &mut ManagerLink<'_>) {
    let storage = replies.call(link, "read_storage", json!({})).await;
    let line = "- messages privés (totaux seulement) : 3 conversations, 4 messages, 1 fichier, ";
    assert!(storage.contains(line), "{storage}");
    assert!(
        storage.contains("- photo du serveur : 2 Kio\n"),
        "{storage}"
    );
    let purge = json!({ "kind": "direct_messages_older_than", "days": 7 });
    let plan = replies.call(link, "plan_cleanup", purge.clone()).await;
    assert!(
        plan.contains("Partirait : 4 messages, 1 fichier, 20 o."),
        "{plan}"
    );
    let refused = replies.call(link, "apply_cleanup", purge.clone()).await;
    assert!(refused.contains("Rien n'a été supprimé"), "{refused}");
    let storage = replies.call(link, "read_storage", json!({})).await;
    assert!(storage.contains(line), "nothing left: {storage}");
    let mut allowed = purge;
    allowed["allow_deletions"] = json!(true);
    let done = replies.call(link, "apply_cleanup", allowed).await;
    assert!(
        done.contains("Parti : 4 messages, 1 fichier, 20 o."),
        "{done}"
    );
    let storage = replies.call(link, "read_storage", json!({})).await;
    let line = "- messages privés (totaux seulement) : 3 conversations, 0 message, 0 fichier, 0 o";
    assert!(storage.contains(line), "{storage}");
}

/// The configuration tools: `[direct_messages]` and `server_photo` read,
/// planned and set.
async fn configuration(replies: &mut Replies, link: &mut ManagerLink<'_>) {
    let config = replies.call(link, "read_config", json!({})).await;
    let revision = config.lines().next().unwrap();
    let revision = revision.trim_start_matches("Révision : ").to_owned();
    let (_, toml) = config.split_once("\n\n").unwrap();
    for line in ["[direct_messages]", "enabled = true", "groups = true"] {
        assert!(toml.contains(line), "{line} in {toml}");
    }
    assert!(toml.contains("keep = \"forever\"") && toml.contains("server_photo = true"));
    let wanted = toml
        .replace("groups = true", "groups = false")
        .replace("keep = \"forever\"", "keep = 30")
        .replace("server_photo = true", "server_photo = false");
    let arguments = json!({ "toml": wanted, "base_revision": revision });
    let plan = replies.call(link, "plan_config", arguments.clone()).await;
    assert!(plan.contains("[modification]"), "{plan}");
    assert!(!plan.contains("[suppression]"), "{plan}");
    let applied = replies.call(link, "apply_config", arguments).await;
    assert!(applied.starts_with("Configuration appliquée"), "{applied}");
    let config = replies.call(link, "read_config", json!({})).await;
    for line in ["groups = false", "keep = 30", "server_photo = false"] {
        assert!(config.contains(line), "{line} in {config}");
    }
}

/// The moderation tools, on a witness who never wrote in a conversation.
async fn moderation(replies: &mut Replies, link: &mut ManagerLink<'_>, witness: &Identity) {
    let users = replies.call(link, "list_users", json!({})).await;
    assert!(users.contains("« témoin »"), "{users}");
    let line = users
        .lines()
        .find(|line| line.contains("« témoin »"))
        .unwrap();
    // « - user_id 5 : « témoin » (membre) »
    let id: u64 = line.split(' ').nth(2).unwrap().parse().unwrap();
    let kicked = replies.call(link, "kick", json!({ "user_id": id })).await;
    let banned = replies.call(link, "ban", json!({ "user_id": id })).await;
    let key = witness.public_key().to_hex();
    let unbanned = replies
        .call(link, "unban", json!({ "public_key": key }))
        .await;
    for reply in [kicked, banned, unbanned] {
        assert!(!reply.contains("refusé"), "{reply}");
    }
}

/// F330, F371: each tool answers on a server full of conversations, and
/// none of its replies names what they hold.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn no_tool_reply_shows_anything_of_a_conversation() {
    let data = tempfile::tempdir().unwrap();
    let tool = Arc::new(Identity::generate().unwrap());
    let photographer = Identity::generate().unwrap();
    let (server, clock) = server(&data, [&tool, &photographer]).await;
    set_server_photo(&server, &photographer).await;
    let known_dir = tempfile::tempdir().unwrap();
    let known = KnownServers::load(known_dir.path()).unwrap();
    let (mut manager, _voice) = ServerManager::new(tool.clone(), known, ManagerOptions::default());
    let id = manager.add_server(request(&server, "outil")).unwrap();
    wait_users(&mut manager, id, |users| !users.is_empty()).await;
    let tool_id = manager.state(id).unwrap().user_id();
    let participants = fill(&server, tool_id).await;
    let witness = Identity::generate().unwrap();
    let _witness = member(&server, "témoin", Some(&witness)).await;
    wait_users(&mut manager, id, |users| {
        users.len() == 2 && !participants.iter().any(|user| users.contains(user))
    })
    .await;
    clock.advance_seconds(10 * DAY_SECONDS);

    let mut replies = Replies(Vec::new());
    let mut link = ManagerLink::new(&mut manager, id, tool.public_key());
    storage_and_purge(&mut replies, &mut link).await;
    configuration(&mut replies, &mut link).await;
    moderation(&mut replies, &mut link, &witness).await;
    drop(link);
    for reply in &replies.0 {
        for secret in SECRETS {
            assert!(!reply.contains(secret), "{secret} in {reply}");
        }
        for user in participants {
            assert!(
                !reply.contains(&format!("user_id {user} ")),
                "{user} in {reply}"
            );
        }
    }
    assert_eq!(replies.0.len(), 14, "every tool was called");
    manager.shutdown().await;
    server.shutdown().await;
}
