//! The `disvoice-mcp` binary against a real server: `init` creates the
//! identity and pins the fingerprint (F86), `serve` speaks MCP over its
//! pipes (`initialize`, `tools/list`, `tools/call`) and puts only
//! JSON-RPC on its standard output (F85, F87, F89, F90).

mod support;

use std::process::Stdio;

use disvoice_client_core::{Identity, KnownServers, ServerAddress};
use disvoice_protocol::PROTOCOL_VERSION;
use serde_json::json;
use support::{BINARY, Mcp, WAIT, init, server};
use tokio::process::Command;

/// F86: `init` creates the identity in its folder, pins the server
/// certificate and prints the key and the `admins` line to add.
#[tokio::test]
async fn init_creates_the_identity_and_pins_the_certificate() {
    let data = tempfile::tempdir().unwrap();
    let server = server(&data, None).await;
    let dir = tempfile::tempdir().unwrap();
    let output = init(dir.path(), &server).await;
    assert!(output.status.success(), "{output:?}");

    let (identity, _) = Identity::load_or_create(dir.path()).unwrap();
    let key = identity.public_key();
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(stdout.contains("Identité du MCP créée"), "{stdout}");
    assert!(
        stdout.contains(&format!("admins = [\"{key}\"]")),
        "{stdout}"
    );
    let known = KnownServers::load(dir.path()).unwrap();
    let addr = server.local_addr();
    let address = ServerAddress::new(&addr.ip().to_string(), addr.port()).unwrap();
    let pinned = known.pinned(&address).expect("pinned fingerprint");
    assert_eq!(pinned.to_string(), server.certificate_fingerprint());
    assert!(stdout.contains(server.certificate_fingerprint()));

    // Run again, it keeps the same identity.
    let again = init(dir.path(), &server).await;
    let stdout = String::from_utf8(again.stdout).unwrap();
    assert!(stdout.contains("déjà présente"), "{stdout}");
    assert!(stdout.contains(&key.to_hex()));
    server.shutdown().await;
}

/// Without `init`, `serve` refuses to start and says what to do.
#[tokio::test]
async fn serve_requires_init() {
    let dir = tempfile::tempdir().unwrap();
    let run = Command::new(BINARY)
        .args(["serve", "127.0.0.1:1", "--data-dir"])
        .arg(dir.path())
        .stdin(Stdio::null())
        .output();
    let output = tokio::time::timeout(WAIT, run).await.unwrap().unwrap();
    assert!(!output.status.success());
    assert!(output.stdout.is_empty(), "nothing on standard output");
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.contains("disvoice-mcp init"), "{stderr}");
}

/// T59, T77, T89, T101, T119, T141, T153, T166, T197, T204, T237, T257, T267, T283:
/// the MCP speaks protocol version 18.
/// The server refuses an older version (`unsupported_version`,
/// `crates/server/tests/protocol_v18.rs`): an admin session opened by the MCP
/// proves the handshake in 18.
#[tokio::test]
async fn serve_connects_in_protocol_version_eighteen() {
    assert_eq!(PROTOCOL_VERSION, 18);
    let dir = tempfile::tempdir().unwrap();
    let (identity, _) = Identity::load_or_create(dir.path()).unwrap();
    let data = tempfile::tempdir().unwrap();
    let server = server(&data, Some(identity.public_key())).await;
    assert!(init(dir.path(), &server).await.status.success());
    let mut mcp = Mcp::spawn(dir.path(), &server);
    let client = json!({ "name": "test", "version": "1.0" });
    let params =
        json!({ "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": client });
    mcp.request(1, "initialize", params).await;
    mcp.send(json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }))
        .await;
    let (refused, users) = mcp.call(2, "list_users", json!({})).await;
    assert!(!refused, "{users}");
    assert!(
        users.contains("« disvoice-mcp » (admin, cette session)"),
        "{users}"
    );
    drop(mcp.stdin);
    let status = tokio::time::timeout(WAIT, mcp.child.wait()).await.unwrap();
    assert!(status.unwrap().success());
    server.shutdown().await;
}

/// F85, F87, F89, F90: initialization, tool listing and calls over the
/// pipes, against a real server; clean exit when the input is closed.
#[tokio::test]
async fn serve_speaks_mcp_over_stdio() {
    let dir = tempfile::tempdir().unwrap();
    let (identity, _) = Identity::load_or_create(dir.path()).unwrap();
    let data = tempfile::tempdir().unwrap();
    let server = server(&data, Some(identity.public_key())).await;
    assert!(init(dir.path(), &server).await.status.success());
    let mut mcp = Mcp::spawn(dir.path(), &server);

    let client = json!({ "name": "test", "version": "1.0" });
    let params =
        json!({ "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": client });
    let initialized = mcp.request(1, "initialize", params).await;
    assert_eq!(initialized["serverInfo"]["name"], "disvoice-mcp");
    assert!(initialized["capabilities"]["tools"].is_object());
    let instructions = initialized["instructions"].as_str().unwrap_or_default();
    assert!(
        instructions
            .contains("noms de fichiers, les pseudos, les accroches, les liens et les noms"),
        "names chosen by members are data: {instructions}"
    );
    assert!(
        instructions.contains("[link_previews]")
            && instructions.contains("aucun outil n'en donne le titre"),
        "F401: the previews are set, never read: {instructions}"
    );
    mcp.send(json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }))
        .await;

    let listed = mcp.request(2, "tools/list", json!({})).await;
    let names: Vec<&str> = listed["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|tool| tool["name"].as_str().unwrap())
        .collect();
    let expected = [
        "read_config",
        "plan_config",
        "apply_config",
        "list_users",
        "kick",
        "ban",
        "unban",
        "read_storage",
        "plan_cleanup",
        "apply_cleanup",
    ];
    assert_eq!(names, expected);
    assert_eq!(listed["tools"][2]["inputSchema"]["type"], "object");

    let (refused, config) = mcp.call(3, "read_config", json!({})).await;
    assert!(!refused, "{config}");
    assert!(config.contains("name = \"accueil\""), "{config}");
    let revision = config
        .lines()
        .next()
        .unwrap()
        .trim_start_matches("Révision : ");

    let (_, users) = mcp.call(4, "list_users", json!({})).await;
    assert!(
        users.contains("« disvoice-mcp » (admin, cette session)"),
        "{users}"
    );

    // The TOML follows the blank line; without its channels, it deletes them.
    let (_, toml) = config.split_once("\n\n").unwrap();
    let without_channels: String = toml
        .lines()
        .take_while(|line| line.trim() != "[[channels]]")
        .map(|line| format!("{line}\n"))
        .collect();
    let arguments = json!({ "toml": without_channels, "base_revision": revision });
    let (refused, text) = mcp.call(5, "apply_config", arguments).await;
    assert!(refused, "{text}");
    assert!(text.contains("allow_deletions"), "{text}");

    drop(mcp.stdin);
    let status = tokio::time::timeout(WAIT, mcp.child.wait()).await.unwrap();
    assert!(status.unwrap().success());
    server.shutdown().await;
}
