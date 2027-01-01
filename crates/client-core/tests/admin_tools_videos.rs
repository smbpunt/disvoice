//! F475: the administration tools of the MCP and the bot, against a real
//! server, read every key of the videos, say in the plan what each one
//! changes, and apply them.

use std::sync::Arc;
use std::time::Duration;

use disvoice_client_core::admin_tools::{ManagerLink, call_tool};
use disvoice_client_core::{
    ConnectRequest, Identity, KnownServers, ManagerOptions, ServerAddress, ServerManager,
};
use disvoice_protocol::Nickname;
use disvoice_server::{Config, ServerOptions, start};
use serde_json::{Value, json};

/// Settings of a server open to everyone.
const OPEN_DEFAULTS: &str = include_str!("../../server/tests/open_defaults.toml");

const WAIT: Duration = Duration::from_secs(10);

/// Each line read on a new server, the wanted one, and what the plan says.
const CHANGES: [(&str, &str, &str); 7] = [
    (
        "share_max_definition = \"1440p\"",
        "share_max_definition = \"720p\"",
        "définition maximale d'un partage d'écran de 1440p à 720p",
    ),
    (
        "share_max_frame_rate = 60",
        "share_max_frame_rate = 30",
        "rythme maximal d'un partage d'écran de 60 à 30",
    ),
    (
        "share_max_bitrate_kbps = 8000",
        "share_max_bitrate_kbps = 6000",
        "débit maximal d'un partage d'écran de 8000 à 6000",
    ),
    (
        "webcams_per_channel = 8",
        "webcams_per_channel = 4",
        "nombre maximal de webcams par canal de 8 à 4",
    ),
    (
        "webcam_max_definition = \"1080p\"",
        "webcam_max_definition = \"480p\"",
        "définition maximale d'une webcam de 1080p à 480p",
    ),
    (
        "webcam_max_bitrate_kbps = 3000",
        "webcam_max_bitrate_kbps = 900",
        "débit maximal d'une webcam de 3000 à 900",
    ),
    (
        "webcam = [\"Tout le monde\"]",
        "webcam = []",
        "allumer sa webcam : admins seulement",
    ),
];

/// Text of an accepted call.
async fn tool(link: &mut ManagerLink<'_>, name: &str, arguments: Value) -> String {
    let call = call_tool(link, name, arguments);
    let reply = tokio::time::timeout(WAIT, call).await.unwrap();
    assert!(!reply.is_refused(), "{name}: {}", reply.text());
    reply.text().to_owned()
}

#[tokio::test]
async fn the_tools_read_plan_and_apply_the_keys_of_the_videos() {
    let (data, home) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (identity, _) = Identity::load_or_create(home.path()).unwrap();
    let config = Config::from_toml(&format!(
        "name = \"Test\"\nmax_users = 10\nadmins = [\"{}\"]\n\
         [[channels]]\nname = \"salon\"\ntype = \"voice\"\n\
         {OPEN_DEFAULTS}[network]\nbind_address = \"127.0.0.1\"\nwebsocket_port = 0\naudio_port = 0\n",
        identity.public_key().to_hex()
    ))
    .unwrap();
    let options = ServerOptions::new(config, data.path().to_path_buf());
    let server = start(options).await.unwrap();
    let (address, key) = (server.local_addr(), identity.public_key());
    let known = KnownServers::load(home.path()).unwrap();
    let options = ManagerOptions::default();
    let (mut manager, _voice) = ServerManager::new(Arc::new(identity), known, options);
    let request = ConnectRequest {
        address: ServerAddress::new(&address.ip().to_string(), address.port()).unwrap(),
        nickname: Nickname::new("mcp").unwrap(),
        password: None,
    };
    let id = manager.add_server(request).unwrap();
    let mut link = ManagerLink::new(&mut manager, id, key);

    let read = tool(&mut link, "read_config", json!({})).await;
    let (first, toml) = read.split_once('\n').unwrap();
    let revision = first.strip_prefix("Révision : ").unwrap();
    // Up to the first key, what the tool says is not TOML.
    let mut wanted = toml[toml.find("config_version").unwrap()..].to_owned();
    for (from, to, _) in CHANGES {
        assert!(wanted.contains(from), "{from} missing:\n{read}");
        wanted = wanted.replace(from, to);
    }
    let arguments = json!({ "toml": wanted, "base_revision": revision });
    let plan = tool(&mut link, "plan_config", arguments.clone()).await;
    for (_, _, said) in CHANGES {
        assert!(plan.contains(said), "{said} missing:\n{plan}");
    }
    tool(&mut link, "apply_config", arguments).await;
    let read = tool(&mut link, "read_config", json!({})).await;
    for (_, to, _) in CHANGES {
        assert!(read.contains(to), "{to} missing:\n{read}");
    }
    server.shutdown().await;
}
