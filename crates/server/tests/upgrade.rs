//! A real server on the database of another version: a more recent one is
//! refused before any write (F630), an older one is copied, then migrated
//! (F631).

mod common;
mod frozen_common;
mod mirror_common;
mod support;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use common::Client;
use disvoice_protocol::{ChannelId, MessageBody};
use disvoice_server::StartError;
use frozen_common::{VERSION_30, someone};
use mirror_common::{Paths, channel_block, mirror_file, start_mirrored, try_start};
use rusqlite::Connection;

fn base(paths: &Paths) -> PathBuf {
    paths.data.join("disvoice.sqlite")
}

fn version(database: &Path) -> i64 {
    let connection = Connection::open(database).unwrap();
    connection
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .unwrap()
}

fn execute(paths: &Paths, sql: &str) {
    let connection = Connection::open(base(paths)).unwrap();
    connection.execute_batch(sql).unwrap();
}

/// The version of this server.
async fn current_version() -> i64 {
    let (paths, _) = used_server(&Client::new()).await;
    version(&base(&paths))
}

/// Copies made before a migration.
fn copies(paths: &Paths) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(paths.data.join("backups")) else {
        return Vec::new();
    };
    let files = entries.map(|entry| entry.unwrap().path());
    let mut copies: Vec<PathBuf> = files
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == "sqlite")
        })
        .collect();
    copies.sort();
    copies
}

/// Every file and folder under `folder`, with the content of the files.
fn content(folder: &Path) -> BTreeMap<PathBuf, Option<Vec<u8>>> {
    let mut found = BTreeMap::new();
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            found.extend(content(&path));
            found.insert(path, None);
        } else {
            let bytes = std::fs::read(&path).unwrap();
            found.insert(path, Some(bytes));
        }
    }
    found
}

/// A server that ran once, stopped, with one message in its channel.
async fn used_server(admin: &Client) -> (Paths, ChannelId) {
    let paths = Paths::new();
    paths.write(&mirror_file(admin, &channel_block(None, "accueil", "text")));
    let server = start_mirrored(&paths).await;
    let mut chief = admin
        .connect(server.local_addr(), "chef", None)
        .await
        .unwrap();
    let channel = chief.welcome().server.channels[0].id;
    let body = MessageBody::new("gardé").unwrap();
    chief.send_message(channel, body).await.unwrap();
    chief.close().await.unwrap();
    server.shutdown().await;
    (paths, channel)
}

/// A server of version 30, stopped, and its admin.
fn older_server() -> (Paths, Client) {
    let (paths, admin) = (Paths::new(), someone(1));
    paths.write(&mirror_file(&admin, ""));
    std::fs::create_dir(&paths.data).unwrap();
    std::fs::copy(VERSION_30, base(&paths)).unwrap();
    (paths, admin)
}

async fn refusal(paths: &Paths) -> String {
    match try_start(paths, None).await {
        Err(StartError::Store(error)) => error.to_string(),
        Err(error) => panic!("refusal of the database expected: {error}"),
        Ok(_) => panic!("refusal expected, server started"),
    }
}

/// Restarted again and again, as Docker does: neither the database, nor the
/// configuration file, nor anything else in the folder changes.
#[tokio::test]
async fn a_more_recent_database_stops_the_startup_before_any_write() {
    let (paths, _) = used_server(&Client::new()).await;
    let newer = version(&base(&paths)) + 1;
    execute(&paths, &format!("PRAGMA user_version = {newer}"));
    // Both would be written again.
    std::fs::remove_dir(paths.data.join("gifs")).unwrap();
    paths.write(&paths.read().replace("\"accueil\"", "\"entrée\""));
    let before = content(paths.dir.path());

    for _ in 0..3 {
        let refused = refusal(&paths).await;
        let expected = format!("is in version {newer}, but this server only knows versions up");
        assert!(refused.contains(&expected), "{refused}");
        assert!(refused.contains("Update the server"), "{refused}");
        assert_eq!(content(paths.dir.path()), before);
    }
}

/// The database of the previous version is copied, then migrated: the server
/// starts with its messages, and the copy is the database as it was.
#[tokio::test]
async fn an_older_database_is_copied_then_migrated() {
    let current = current_version().await;
    let (paths, admin) = older_server();

    let server = start_mirrored(&paths).await;
    let mut chief = admin
        .connect(server.local_addr(), "chef", None)
        .await
        .unwrap();
    let channel = chief.welcome().server.channels[0].id;
    let page = chief.fetch_history(channel, None).await.unwrap();
    assert_eq!(page.messages.len(), 1);
    chief.close().await.unwrap();
    server.shutdown().await;
    assert_eq!(version(&base(&paths)), current);

    let made = copies(&paths);
    let [copy] = made.as_slice() else {
        panic!("one copy expected: {made:?}");
    };
    let name = copy.file_name().unwrap().to_str().unwrap();
    assert!(name.starts_with("before-migration-20"), "{name}");
    assert!(name.ends_with("-v30.sqlite"), "{name}");
    assert_eq!(version(copy), 30);
    let body: String = Connection::open(copy)
        .unwrap()
        .query_row("SELECT body FROM messages", [], |row| row.get(0))
        .unwrap();
    assert_eq!(body, "gardé");

    // Up to date from now on: no other copy.
    start_mirrored(&paths).await.shutdown().await;
    assert_eq!(copies(&paths), made);
}

/// A server that cannot migrate and restarts again and again makes one copy;
/// put back, it gives the database as it was.
#[tokio::test]
async fn a_startup_that_fails_again_and_again_makes_one_copy() {
    let (paths, _) = older_server();
    // Migration 0031 creates this table.
    execute(&paths, "CREATE TABLE channel_access (id INTEGER)");
    for _ in 0..4 {
        let refused = refusal(&paths).await;
        assert!(refused.contains("channel_access"), "{refused}");
    }
    assert_eq!(copies(&paths).len(), 1);
    assert_eq!(version(&base(&paths)), 30);
}

/// No copy, no migration.
#[tokio::test]
async fn a_database_that_cannot_be_copied_is_not_migrated() {
    let (paths, _) = older_server();
    let folder = paths.data.join("backups");
    std::fs::write(&folder, b"not a folder").unwrap();
    let refused = refusal(&paths).await;
    for expected in ["Nothing was migrated", "The copy needs", "MiB"] {
        assert!(refused.contains(expected), "{refused}");
    }
    assert_eq!(version(&base(&paths)), 30);

    std::fs::remove_file(&folder).unwrap();
    start_mirrored(&paths).await.shutdown().await;
    assert_eq!(copies(&paths).len(), 1);
}
