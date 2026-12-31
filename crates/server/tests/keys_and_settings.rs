//! Admins and bans by public key, settings modifiable live
//! (F76, F90). The database is written next to the server, as will
//! the application of a configuration and the mirror file.

mod common;
mod support;

use std::path::Path;

use common::{Client, config, config_with_admin, start_server};
use disvoice_client_core::Role;
use disvoice_client_core::{ConnectError, Connection};
use disvoice_protocol::{
    BanExpiry, ChannelKind, ChannelName, ChannelType, ErrorCode, ServerMessage,
};
use rusqlite::Connection as Database;
use support::wait_for;

/// Name of the database file in the data folder.
const DATABASE_FILE: &str = "disvoice.sqlite";

/// Runs `sql` on the database of a server, running or stopped.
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
        Err(other) => panic!("refusal expected, got {other:?}"),
        Ok(_) => panic!("refusal expected, connection accepted"),
    }
}

/// A key declared admin before the first connection of its identity (the
/// MCP key) is admin from its arrival, and stays so after a restart
/// without it in the file: the database is authoritative.
#[tokio::test]
async fn admin_key_declared_before_first_connection() {
    let data = tempfile::tempdir().unwrap();
    let mcp = Client::new();
    let server = start_server(config_with_admin(&mcp, ""), data.path()).await;
    let first = mcp.connect(server.local_addr(), "mcp", None).await.unwrap();
    assert_eq!(first.welcome().role(), Role::Admin);
    first.close().await.unwrap();
    server.shutdown().await;

    let server = start_server(config(""), data.path()).await;
    let again = mcp.connect(server.local_addr(), "mcp", None).await.unwrap();
    assert_eq!(again.welcome().role(), Role::Admin);
    let member = Client::new()
        .connect(server.local_addr(), "membre", None)
        .await
        .unwrap();
    assert_eq!(member.welcome().role(), Role::Member);
    server.shutdown().await;
}

/// A key banned before the first connection of its identity is refused
/// from its arrival.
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

/// The maximum number of users is re-read from the database at each connection: changed,
/// it applies without restart. Open sessions stay.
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

/// The default bitrate is read from the database at each voice channel creation.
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
