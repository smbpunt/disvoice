//! Admins et bannissements par clé publique, réglages modifiables à chaud
//! (F76, F90). La base est écrite à côté du serveur, comme le feront
//! l'application d'une configuration et le fichier miroir.

mod common;
mod support;

use std::path::Path;

use common::{Client, config, config_with_admin, start_server};
use disvoice_client_core::{ConnectError, Connection};
use disvoice_protocol::{
    BanExpiry, ChannelKind, ChannelName, ChannelType, ErrorCode, Role, ServerMessage,
};
use rusqlite::Connection as Database;
use support::wait_for;

/// Nom du fichier de base dans le dossier de données.
const DATABASE_FILE: &str = "disvoice.sqlite";

/// Exécute `sql` sur la base d'un serveur, en marche ou arrêté.
fn write_database(data_dir: &Path, sql: &str, params: impl rusqlite::Params) {
    let database = Database::open(data_dir.join(DATABASE_FILE)).unwrap();
    database
        .busy_timeout(std::time::Duration::from_secs(5))
        .unwrap();
    database.execute(sql, params).unwrap();
}

fn refused(result: Result<Connection, ConnectError>) -> ErrorCode {
    match result {
        Err(ConnectError::Rejected(code)) => code,
        Err(other) => panic!("refus attendu, reçu {other:?}"),
        Ok(_) => panic!("refus attendu, connexion acceptée"),
    }
}

/// Une clé déclarée admin avant la première connexion de son identité (la
/// clé du MCP) est admin dès son arrivée, et le reste après un redémarrage
/// sans elle dans le fichier : la base fait foi.
#[tokio::test]
async fn admin_key_declared_before_first_connection() {
    let data = tempfile::tempdir().unwrap();
    let mcp = Client::new();
    let server = start_server(config_with_admin(&mcp, ""), data.path()).await;
    let first = mcp.connect(server.local_addr(), "mcp", None).await.unwrap();
    assert_eq!(first.welcome().role, Role::Admin);
    first.close().await.unwrap();
    server.shutdown().await;

    let server = start_server(config(""), data.path()).await;
    let again = mcp.connect(server.local_addr(), "mcp", None).await.unwrap();
    assert_eq!(again.welcome().role, Role::Admin);
    let member = Client::new()
        .connect(server.local_addr(), "membre", None)
        .await
        .unwrap();
    assert_eq!(member.welcome().role, Role::Member);
    server.shutdown().await;
}

/// Une clé bannie avant la première connexion de son identité est refusée
/// dès son arrivée.
#[tokio::test]
async fn never_seen_key_can_be_banned() {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config(""), data.path()).await;
    let stranger = Client::new();
    let key = stranger.identity.public_key();
    write_database(
        data.path(),
        "INSERT INTO bans (public_key, created_at, expires_at) VALUES (?1, 0, NULL)",
        [key.as_bytes().as_slice()],
    );
    let attempt = stranger.connect(server.local_addr(), "inconnu", None).await;
    assert_eq!(
        refused(attempt),
        ErrorCode::Banned {
            expiry: BanExpiry::Permanent
        }
    );
    server.shutdown().await;
}

/// Le maximum d'utilisateurs est relu en base à chaque connexion : changé,
/// il s'applique sans redémarrage. Les sessions ouvertes restent.
#[tokio::test]
async fn max_users_changes_without_restart() {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config(""), data.path()).await;
    let set_max_users = |value: u32| {
        write_database(data.path(), "UPDATE settings SET max_users = ?1", [value]);
    };
    set_max_users(1);
    let alice = Client::new()
        .connect(server.local_addr(), "alice", None)
        .await
        .unwrap();
    let bob = Client::new();
    let full = bob.connect(server.local_addr(), "bob", None).await;
    assert_eq!(refused(full), ErrorCode::ServerFull);

    set_max_users(2);
    let bob = bob.connect(server.local_addr(), "bob", None).await.unwrap();
    set_max_users(1);
    let carol = Client::new()
        .connect(server.local_addr(), "carol", None)
        .await;
    assert_eq!(refused(carol), ErrorCode::ServerFull);
    drop((alice, bob));
    server.shutdown().await;
}

/// Le débit par défaut est lu en base à chaque création de canal vocal.
#[tokio::test]
async fn default_bitrate_is_read_from_the_database() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, ""), data.path()).await;
    let mut chief = admin
        .connect(server.local_addr(), "chef", None)
        .await
        .unwrap();
    write_database(
        data.path(),
        "UPDATE settings SET default_bitrate_kbps = 96",
        [],
    );
    let name = ChannelName::new("salon").unwrap();
    chief
        .create_channel(None, name, ChannelType::Voice)
        .await
        .unwrap();
    let changed = wait_for(&mut chief, |m| {
        matches!(m, ServerMessage::LayoutChanged { .. })
    })
    .await;
    let ServerMessage::LayoutChanged { channels, .. } = changed else {
        unreachable!()
    };
    let created = channels
        .iter()
        .find(|c| c.name.as_str() == "salon")
        .unwrap();
    assert!(matches!(created.kind, ChannelKind::Voice { bitrate, .. } if bitrate.kbps() == 96));
    server.shutdown().await;
}
