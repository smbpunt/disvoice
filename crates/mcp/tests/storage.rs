//! Storage, cleanups and the settings of V1.6 through the `disvoice-mcp`
//! binary, against a real server (F262): read the storage, plan a cleanup
//! without removing anything, refuse it without `allow_deletions`, do it
//! with; non-admin identity refused; files per channel, retention, quotas
//! and GIF library read and set through the configuration.

mod support;

use std::path::Path;

use disvoice_client_core::{
    ConnectRequest, Connection, Identity, KnownServers, ServerAddress, connect,
};
use disvoice_protocol::{ClientMessage, MessageBody, Nickname, OutgoingContent, ServerMessage};
use disvoice_server::RunningServer;
use serde_json::json;
use support::{Mcp, WAIT, init, server};
use tempfile::TempDir;

/// Settings of a server open to everyone.
const OPEN_DEFAULTS: &str = include_str!("../../server/tests/open_defaults.toml");

/// MCP identity, declared admin or not, and its server.
async fn bench(admin: bool) -> (TempDir, TempDir, RunningServer, Identity) {
    let dir = tempfile::tempdir().unwrap();
    let (identity, _) = Identity::load_or_create(dir.path()).unwrap();
    let data = tempfile::tempdir().unwrap();
    let server = server(&data, admin.then(|| identity.public_key())).await;
    assert!(init(dir.path(), &server).await.status.success());
    (dir, data, server, identity)
}

/// A member who writes `count` messages in « accueil », each one seen
/// stored before the next.
async fn member_writes(server: &RunningServer, count: usize) -> Connection {
    let identity = Identity::generate().unwrap();
    let known_dir = tempfile::tempdir().unwrap();
    let mut known = KnownServers::load(known_dir.path()).unwrap();
    let addr = server.local_addr();
    let request = ConnectRequest {
        address: ServerAddress::new(&addr.ip().to_string(), addr.port()).unwrap(),
        nickname: Nickname::new("membre").unwrap(),
        password: None,
    };
    let mut connection = connect(&request, &identity, &mut known).await.unwrap();
    let channel = connection.welcome().server.channels[0].id;
    for n in 0..count {
        let body = MessageBody::new(format!("message {n}")).unwrap();
        let message = ClientMessage::SendMessage {
            channel_id: channel,
            content: OutgoingContent::text(body),
            reply_to: None,
        };
        connection.send(message).await.unwrap();
        loop {
            let received = tokio::time::timeout(WAIT, connection.next_message())
                .await
                .unwrap()
                .unwrap();
            if let ServerMessage::MessageCreated { .. } = received {
                break;
            }
        }
    }
    connection
}

async fn start(dir: &Path, server: &RunningServer) -> Mcp {
    Mcp::start(dir, server).await
}

/// F255, F256, F262: storage read, cleanup planned without removing
/// anything, refused without `allow_deletions`, done with it.
#[tokio::test]
async fn cleanup_is_planned_refused_then_done() {
    let (dir, _data, server, _identity) = bench(true).await;
    let _member = member_writes(&server, 2).await;
    let mut mcp = start(dir.path(), &server).await;

    let (refused, storage) = mcp.call(2, "read_storage", json!({})).await;
    assert!(!refused, "{storage}");
    assert!(storage.contains("- base de données : "), "{storage}");
    assert!(
        storage.contains("- « #accueil » (channel_id 1) : 2 messages, 0 fichier, 0 o"),
        "{storage}"
    );
    let cleanup = json!({ "kind": "channel_messages", "channel_id": 1 });
    let (refused, plan) = mcp.call(3, "plan_cleanup", cleanup.clone()).await;
    assert!(!refused, "{plan}");
    assert!(plan.contains("vider « #accueil » (channel_id 1)"), "{plan}");
    assert!(plan.contains("Partirait : 2 messages"), "{plan}");

    let (refused, text) = mcp.call(4, "apply_cleanup", cleanup.clone()).await;
    assert!(refused, "{text}");
    assert!(text.contains("allow_deletions"), "{text}");
    let (_, storage) = mcp.call(5, "read_storage", json!({})).await;
    assert!(storage.contains("2 messages"), "nothing removed: {storage}");

    let mut allowed = cleanup;
    allowed["allow_deletions"] = json!(true);
    let (refused, text) = mcp.call(6, "apply_cleanup", allowed).await;
    assert!(!refused, "{text}");
    assert!(text.contains("Parti : 2 messages"), "{text}");
    let (_, storage) = mcp.call(7, "read_storage", json!({})).await;
    assert!(!storage.contains("2 messages"), "{storage}");
    mcp.stop().await;
    server.shutdown().await;
}

/// F85, F262: an identity that is not admin is refused by the server for
/// each storage tool, with the key to declare.
#[tokio::test]
async fn storage_tools_refuse_a_non_admin_identity() {
    let (dir, _data, server, identity) = bench(false).await;
    let mut mcp = start(dir.path(), &server).await;
    let key = format!("admins = [\"{}\"]", identity.public_key());
    let calls = [
        ("read_storage", json!({})),
        (
            "plan_cleanup",
            json!({ "kind": "files_older_than", "days": 30 }),
        ),
        (
            "apply_cleanup",
            json!({ "kind": "channel_files", "channel_id": 1, "allow_deletions": true }),
        ),
    ];
    for (id, (name, arguments)) in (2..).zip(calls) {
        let (refused, text) = mcp.call(id, name, arguments).await;
        assert!(refused, "{name}: {text}");
        assert!(text.contains("n'est pas admin"), "{name}: {text}");
        assert!(text.contains(&key), "{name}: {text}");
    }
    mcp.stop().await;
    server.shutdown().await;
}

/// Wanted configuration: the bench server with the settings of V1.6.
fn with_storage_settings(identity: &Identity) -> String {
    format!(
        "config_version = 3\nname = \"Test\"\nmax_users = 10\n\
         admins = [\"{}\"]\n\
         {OPEN_DEFAULTS}[network]\nbind_address = \"127.0.0.1\"\nwebsocket_port = 0\naudio_port = 0\n\
         [storage]\nmax_file_mb = 20\ntotal_quota_mb = 500\nmember_quota_mb = 50\n\
         alert_percent = 95\ngif_library = \"disabled\"\n\
         [[channels]]\nid = 1\nname = \"accueil\"\ntype = \"text\"\nsend_files = []\n\
         keep_files = 30\nkeep_messages = 365\n",
        identity.public_key()
    )
}

/// F76, F262, F267, F270: files per channel, retention, quotas, the alert
/// threshold and the GIF library are read, planned and set through the
/// configuration tools.
#[tokio::test]
async fn storage_settings_go_through_the_configuration() {
    let (dir, _data, server, identity) = bench(true).await;
    let mut mcp = start(dir.path(), &server).await;

    let (_, config) = mcp.call(2, "read_config", json!({})).await;
    assert!(config.contains("[storage]"), "{config}");
    assert!(config.contains("gif_library = \"enabled\""), "{config}");
    assert!(config.contains("alert_percent = 80"), "{config}");
    assert!(config.contains("keep_files = \"forever\""), "{config}");
    let revision = config.lines().next().unwrap();
    let revision = revision.trim_start_matches("Révision : ").to_owned();
    let arguments = json!({ "toml": with_storage_settings(&identity), "base_revision": revision });

    let (refused, plan) = mcp.call(3, "plan_config", arguments.clone()).await;
    assert!(!refused, "{plan}");
    assert!(plan.contains("[modification]"), "{plan}");
    assert!(plan.contains("500 Mio"), "{plan}");
    assert!(plan.contains("seuil d'alerte 80 % → 95 %"), "{plan}");
    let (_, unchanged) = mcp.call(4, "read_config", json!({})).await;
    assert!(unchanged.contains(&revision), "the plan changes nothing");

    let (refused, applied) = mcp.call(5, "apply_config", arguments).await;
    assert!(!refused, "{applied}");
    assert!(applied.starts_with("Configuration appliquée"), "{applied}");
    let (_, config) = mcp.call(6, "read_config", json!({})).await;
    for line in [
        "send_files = []",
        "keep_files = 30",
        "keep_messages = 365",
        "max_file_mb = 20",
        "total_quota_mb = 500",
        "member_quota_mb = 50",
        "alert_percent = 95",
        "gif_library = \"disabled\"",
    ] {
        assert!(config.contains(line), "{line} in {config}");
    }
    mcp.stop().await;
    server.shutdown().await;
}
