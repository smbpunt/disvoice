//! Conversations through the `disvoice-mcp` binary, against a real server
//! (F330, F371): no tool opens, lists or reads one, even one written to
//! the MCP; the storage gives their totals, the purge of old messages is
//! planned and refused without `allow_deletions`, and so is a `keep` of
//! `[direct_messages]` shortened over them.

mod support;

use std::sync::Arc;

use disvoice_client_core::{
    ConnectRequest, Connection, Identity, KnownServers, ServerAddress, connect,
};
use disvoice_protocol::{
    ChannelId, ClientMessage, ConversationName, DirectEvent, DirectRequest, GroupInvitees,
    MessageBody, Nickname, OutgoingContent, ServerMessage, Timestamp, UserId,
};
use disvoice_server::{ManualClock, RunningServer};
use serde_json::{Value, json};
use support::{Mcp, WAIT, init, server_clocked};

const DAY_SECONDS: i64 = 24 * 60 * 60;

/// What the conversations hold; none of it may reach a reply.
const SECRETS: [&str; 6] = [
    "texte-confidentiel",
    "ecrit-au-mcp",
    "groupe-confidentiel",
    "message-de-groupe",
    "plume",
    "zephyr",
];

async fn member(server: &RunningServer, nickname: &str) -> Connection {
    let known_dir = tempfile::tempdir().unwrap();
    let mut known = KnownServers::load(known_dir.path()).unwrap();
    let addr = server.local_addr();
    let request = ConnectRequest {
        address: ServerAddress::new(&addr.ip().to_string(), addr.port()).unwrap(),
        nickname: Nickname::new(nickname).unwrap(),
        password: None,
    };
    connect(&request, &Identity::generate().unwrap(), &mut known)
        .await
        .unwrap()
}

/// Reads up to the message `pick` recognises.
async fn wait_for<T>(
    connection: &mut Connection,
    mut pick: impl FnMut(&ServerMessage) -> Option<T>,
) -> T {
    loop {
        let message = tokio::time::timeout(WAIT, connection.next_message())
            .await
            .unwrap()
            .unwrap();
        if let Some(found) = pick(&message) {
            return found;
        }
    }
}

/// A request of protocol 9 that answers with a conversation: its place.
async fn conversation(connection: &mut Connection, request: DirectRequest) -> ChannelId {
    connection
        .send(ClientMessage::Direct(request))
        .await
        .unwrap();
    wait_for(connection, |message| match message {
        ServerMessage::Direct(DirectEvent::Conversation { conversation, .. }) => {
            Some(conversation.parts().channel_id)
        }
        _ => None,
    })
    .await
}

/// Posts `text` in `place` and waits for its echo.
async fn write(connection: &mut Connection, place: ChannelId, text: &str) {
    let message = ClientMessage::SendMessage {
        channel_id: place,
        content: OutgoingContent::text(MessageBody::new(text).unwrap()),
        reply_to: None,
    };
    connection.send(message).await.unwrap();
    wait_for(connection, |message| match message {
        ServerMessage::MessageCreated { message } => (message.channel_id == place).then_some(()),
        _ => None,
    })
    .await;
}

/// Plume writes to Zephyr, to the MCP, and in a group named with both;
/// then Plume and Zephyr leave.
async fn fill(server: &RunningServer, mcp: UserId) {
    let mut plume = member(server, "plume").await;
    let zephyr = member(server, "zephyr").await;
    let zephyr_id = zephyr.welcome().user_id;
    let to_zephyr = DirectRequest::OpenDirect { user_id: zephyr_id };
    let place = conversation(&mut plume, to_zephyr).await;
    write(&mut plume, place, "texte-confidentiel").await;
    let to_mcp = DirectRequest::OpenDirect { user_id: mcp };
    let place = conversation(&mut plume, to_mcp).await;
    write(&mut plume, place, "ecrit-au-mcp").await;
    let group = DirectRequest::CreateGroup {
        user_ids: GroupInvitees::new(vec![zephyr_id, mcp]).unwrap(),
        name: Some(ConversationName::new("groupe-confidentiel").unwrap()),
    };
    let place = conversation(&mut plume, group).await;
    write(&mut plume, place, "message-de-groupe").await;
}

/// Calls a tool; its reply, kept for the final check.
async fn call(mcp: &mut Mcp, replies: &mut Vec<String>, name: &str, arguments: Value) -> String {
    let id = 10 + replies.len() as u64;
    let (_, text) = mcp.call(id, name, arguments).await;
    replies.push(text.clone());
    text
}

/// `list_users` once Plume and Zephyr are gone from the MCP's view.
async fn users_without_participants(mcp: &mut Mcp, replies: &mut Vec<String>) -> String {
    let deadline = tokio::time::Instant::now() + WAIT;
    loop {
        let users = call(mcp, replies, "list_users", json!({})).await;
        if !users.contains("plume") && !users.contains("zephyr") {
            return users;
        }
        replies.pop();
        assert!(tokio::time::Instant::now() < deadline, "{users}");
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
}

/// The purge of messages that would really leave: planned, then refused
/// without `allow_deletions`; nothing leaves.
async fn purge_refused(mcp: &mut Mcp, replies: &mut Vec<String>) {
    let line = "- messages privés (totaux seulement) : 3 conversations, 3 messages, 0 fichier, 0 o";
    let storage = call(mcp, replies, "read_storage", json!({})).await;
    assert!(storage.contains(line), "{storage}");
    assert!(storage.contains("- photo du serveur : aucune"), "{storage}");
    let purge = json!({ "kind": "direct_messages_older_than", "days": 7 });
    let plan = call(mcp, replies, "plan_cleanup", purge.clone()).await;
    assert!(
        plan.contains("Partirait : 3 messages, 0 fichier, 0 o."),
        "{plan}"
    );
    let refused = call(mcp, replies, "apply_cleanup", purge).await;
    assert!(refused.contains("Rien n'a été supprimé"), "{refused}");
    let storage = call(mcp, replies, "read_storage", json!({})).await;
    assert!(storage.contains(line), "nothing left: {storage}");
}

/// `keep` of `[direct_messages]` shortened over old messages: a deletion,
/// refused without `allow_deletions`.
async fn shortened_keep_refused(mcp: &mut Mcp, replies: &mut Vec<String>) {
    let config = call(mcp, replies, "read_config", json!({})).await;
    let revision = config.lines().next().unwrap();
    let revision = revision.trim_start_matches("Révision : ").to_owned();
    let (_, toml) = config.split_once("\n\n").unwrap();
    for line in [
        "[direct_messages]",
        "keep = \"forever\"",
        "server_photo = true",
    ] {
        assert!(toml.contains(line), "{line} in {toml}");
    }
    let wanted = toml.replace("keep = \"forever\"", "keep = 7");
    let arguments = json!({ "toml": wanted, "base_revision": revision });
    let plan = call(mcp, replies, "plan_config", arguments.clone()).await;
    assert!(plan.contains("[suppression]"), "{plan}");
    let refused = call(mcp, replies, "apply_config", arguments).await;
    assert!(refused.contains("allow_deletions"), "{refused}");
    let config = call(mcp, replies, "read_config", json!({})).await;
    assert!(
        config.contains("keep = \"forever\""),
        "nothing applied: {config}"
    );
}

/// F330, F371: through the binary, no reply holds anything of a
/// conversation; the tools give totals, the purge and the settings.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_mcp_shows_nothing_of_a_conversation() {
    let dir = tempfile::tempdir().unwrap();
    let (identity, _) = Identity::load_or_create(dir.path()).unwrap();
    let data = tempfile::tempdir().unwrap();
    let clock = Arc::new(ManualClock::new(Timestamp(1_795_804_200_000)));
    let server = server_clocked(&data, Some(identity.public_key()), Some(clock.clone())).await;
    assert!(init(dir.path(), &server).await.status.success());
    let mut witness = member(&server, "témoin").await;
    let mut mcp = Mcp::start(dir.path(), &server).await;
    let mcp_id = wait_for(&mut witness, |message| match message {
        ServerMessage::UserConnected { user } if user.nickname.as_str() == "disvoice-mcp" => {
            Some(user.user_id)
        }
        _ => None,
    })
    .await;
    fill(&server, mcp_id).await;

    clock.advance_seconds(10 * DAY_SECONDS);

    let mut replies = Vec::new();
    purge_refused(&mut mcp, &mut replies).await;
    shortened_keep_refused(&mut mcp, &mut replies).await;
    let users = users_without_participants(&mut mcp, &mut replies).await;
    assert!(users.contains("« témoin »"), "{users}");
    for reply in &replies {
        for secret in SECRETS {
            assert!(!reply.contains(secret), "{secret} in {reply}");
        }
    }
    let tools = mcp.request(30, "tools/list", json!({})).await;
    let names = tools["tools"].as_array().unwrap().len();
    assert_eq!(names, 10, "no tool for the conversations: {tools}");
    mcp.stop().await;
    server.shutdown().await;
}
