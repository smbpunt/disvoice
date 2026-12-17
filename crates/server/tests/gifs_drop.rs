//! The drop folder of the library, against a real server (F274): GIFs put
//! in `<data>/gifs/` enter the library by themselves, once, sub-folders
//! included; a GIF removed by an admin does not come back; nothing enters
//! while the library is disabled or the total quota reached, everything
//! enters once that changes; links, hidden files, non-GIFs and files above
//! the maximum size stay out; a stop is not held up by the sweep.

mod common;
mod files_common;
mod gifs_common;
mod raw_common;
mod storage_common;

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use common::{Client, config_with_admin};
use disvoice_protocol::{GifLibraryState, MaxFileSize, StorageLimits};
use disvoice_server::{Config, ManualClock, RunningServer, ServerOptions, start};
use files_common::Session;
use gifs_common::{fetch_page, gif_bytes, gif_named, names, remove, set_library};
use storage_common::{START, fetch, quotas, set_limits};

const CHANNELS: &str = "[[channels]]\nname = \"général\"\ntype = \"text\"\n";

/// Period of the sweeps in the tests.
const SWEEP: Duration = Duration::from_millis(40);

/// The thumbnail the server gives to every GIF of the folder.
const PLACEHOLDER: &[u8] = include_bytes!("../src/gifs/deposit/placeholder.png");

/// Smallest maximum size of a file.
const MIB: usize = 1024 * 1024;

/// Server whose drop folder is swept every `SWEEP`.
async fn start_server(config: Config, data: &Path) -> RunningServer {
    let options = ServerOptions {
        clock: Arc::new(ManualClock::new(START)),
        retention_interval: Duration::ZERO,
        gif_drop_interval: SWEEP,
        ..ServerOptions::new(config, data.to_path_buf())
    };
    start(options).await.expect("server start")
}

/// Writes `bytes` at `relative` in the drop folder of `data`.
fn drop_file(data: &Path, relative: &str, bytes: &[u8]) {
    let path = data.join("gifs").join(relative);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
}

/// A GIF content of exactly `size` bytes.
fn gif_of_size(size: usize) -> Vec<u8> {
    let mut bytes = gif_bytes("");
    bytes.resize(size, b'.');
    bytes
}

/// Waits until the library holds exactly `expected` (sorted names).
async fn until_names(session: &mut Session, expected: &[&str]) {
    for _ in 0..500 {
        if sorted_names(session).await == expected {
            return;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!(
        "library never became {expected:?}: {:?}",
        names(session).await
    );
}

/// Waits until the files dropped before the call have been looked at: a
/// sweep perhaps under way, one that notes them, one that looks at them.
async fn swept(server: &RunningServer) {
    let target = server.gif_drop_sweeps() + 3;
    for _ in 0..1000 {
        if server.gif_drop_sweeps() >= target {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("the drop folder is not swept");
}

async fn sorted_names(session: &mut Session) -> Vec<String> {
    let mut current = names(session).await;
    current.sort();
    current
}

/// Names found by a search of the library.
async fn found(session: &mut Session, query: &str) -> Vec<String> {
    let page = fetch_page(session, Some(query), None).await.unwrap();
    let items = page.items.into_iter();
    items.map(|gif| gif.name.as_str().to_owned()).collect()
}

/// F274: a GIF and a GIF of a sub-folder enter, named after their path,
/// found by the sub-folder and by a word of the name, and stay in the
/// folder; a non-GIF, a hidden file and symbolic links stay out; a second
/// sweep, a restart or the same content under another name add nothing.
#[tokio::test]
async fn dropped_gifs_enter_the_library_once() {
    let data = tempfile::tempdir().unwrap();
    let admin_client = Client::new();
    let config = config_with_admin(&admin_client, CHANNELS);
    let server = start_server(config.clone(), data.path()).await;
    assert!(data.path().join("gifs").is_dir(), "created at startup");
    let mut admin = Session::open(server.local_addr(), &admin_client, "admin").await;
    drop_file(data.path(), "chat.gif", &gif_bytes("chat"));
    drop_file(data.path(), "memes/chat-qui-danse.gif", &gif_bytes("danse"));
    drop_file(data.path(), "notes.txt", b"not a GIF at all");
    drop_file(data.path(), "court.gif", b"GIF89");
    drop_file(data.path(), ".cache.gif", &gif_bytes("hidden"));
    link_outside(data.path());
    swept(&server).await;
    let both = ["chat", "memes/chat-qui-danse"];
    assert_eq!(sorted_names(&mut admin).await, both);
    assert_eq!(found(&mut admin, "memes").await, ["memes/chat-qui-danse"]);
    assert_eq!(found(&mut admin, "danse").await, ["memes/chat-qui-danse"]);
    drop_file(data.path(), "copie.gif", &gif_bytes("chat"));
    swept(&server).await;
    assert_eq!(sorted_names(&mut admin).await, both);
    assert!(
        data.path().join("gifs/chat.gif").is_file(),
        "the file stays"
    );
    let held = (gif_bytes("chat").len() + gif_bytes("danse").len() + PLACEHOLDER.len()) as u64;
    assert_eq!(fetch(&mut admin).await.unwrap().gif_library_bytes, held);
    drop(admin);
    server.shutdown().await;
    let server = start_server(config, data.path()).await;
    let mut admin = Session::open(server.local_addr(), &admin_client, "admin").await;
    swept(&server).await;
    assert_eq!(sorted_names(&mut admin).await, both);
    server.shutdown().await;
}

/// A symbolic link to a GIF and to a folder outside the drop folder, where
/// the system allows it.
fn link_outside(data: &Path) {
    let outside = data.join("dehors.gif");
    std::fs::write(&outside, gif_bytes("dehors")).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(&outside, data.join("gifs/lien.gif")).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(data, data.join("gifs/dossier-lien")).unwrap();
}

/// F274, F251: a GIF of the folder removed by an admin does not come back,
/// neither at the next sweeps nor after a restart.
#[tokio::test]
async fn a_removed_gif_does_not_come_back() {
    let data = tempfile::tempdir().unwrap();
    let admin_client = Client::new();
    let config = config_with_admin(&admin_client, CHANNELS);
    let server = start_server(config.clone(), data.path()).await;
    let mut admin = Session::open(server.local_addr(), &admin_client, "admin").await;
    drop_file(data.path(), "chat.gif", &gif_bytes("chat"));
    until_names(&mut admin, &["chat"]).await;
    let chat = gif_named(&mut admin, "chat").await;
    assert_eq!(remove(&mut admin, chat).await, Ok(()));
    swept(&server).await;
    assert!(names(&mut admin).await.is_empty());
    drop(admin);
    server.shutdown().await;
    let server = start_server(config, data.path()).await;
    let mut admin = Session::open(server.local_addr(), &admin_client, "admin").await;
    swept(&server).await;
    assert!(names(&mut admin).await.is_empty());
    server.shutdown().await;
}

/// F274, F252: nothing enters a disabled library; the waiting GIF enters
/// once it is enabled again.
#[tokio::test]
async fn a_disabled_library_lets_nothing_in_until_enabled() {
    let data = tempfile::tempdir().unwrap();
    let admin_client = Client::new();
    let server = start_server(config_with_admin(&admin_client, CHANNELS), data.path()).await;
    let mut admin = Session::open(server.local_addr(), &admin_client, "admin").await;
    let disabled = set_library(&mut admin, GifLibraryState::Disabled).await;
    assert_eq!(disabled, Ok(()));
    drop_file(data.path(), "chat.gif", &gif_bytes("chat"));
    swept(&server).await;
    assert_eq!(fetch(&mut admin).await.unwrap().gif_library_bytes, 0);
    let enabled = set_library(&mut admin, GifLibraryState::Enabled).await;
    assert_eq!(enabled, Ok(()));
    until_names(&mut admin, &["chat"]).await;
    server.shutdown().await;
}

/// F274, F259: one byte short of the total quota, nothing enters; at
/// exactly the quota (the GIF and its thumbnail), it enters.
#[tokio::test]
async fn a_full_quota_lets_nothing_in_until_freed() {
    let data = tempfile::tempdir().unwrap();
    let admin_client = Client::new();
    let server = start_server(config_with_admin(&admin_client, CHANNELS), data.path()).await;
    let mut admin = Session::open(server.local_addr(), &admin_client, "admin").await;
    let bytes = gif_bytes("chat");
    let held = (bytes.len() + PLACEHOLDER.len()) as u64;
    let short = set_limits(&mut admin, quotas(Some(held - 1), None)).await;
    assert_eq!(short, Ok(()));
    drop_file(data.path(), "chat.gif", &bytes);
    swept(&server).await;
    assert!(names(&mut admin).await.is_empty());
    assert_eq!(
        set_limits(&mut admin, quotas(Some(held), None)).await,
        Ok(())
    );
    until_names(&mut admin, &["chat"]).await;
    assert_eq!(fetch(&mut admin).await.unwrap().gif_library_bytes, held);
    server.shutdown().await;
}

/// F274, F234: a GIF of exactly the maximum size of a file enters, one byte
/// more stays out.
#[tokio::test]
async fn a_gif_above_the_maximum_size_stays_out() {
    let data = tempfile::tempdir().unwrap();
    let admin_client = Client::new();
    let server = start_server(config_with_admin(&admin_client, CHANNELS), data.path()).await;
    let mut admin = Session::open(server.local_addr(), &admin_client, "admin").await;
    let limits = StorageLimits {
        max_file_bytes: MaxFileSize::new(MIB as u64).unwrap(),
        ..quotas(None, None)
    };
    assert_eq!(set_limits(&mut admin, limits).await, Ok(()));
    drop_file(data.path(), "juste.gif", &gif_of_size(MIB));
    drop_file(data.path(), "trop.gif", &gif_of_size(MIB + 1));
    swept(&server).await;
    assert_eq!(sorted_names(&mut admin).await, ["juste"]);
    server.shutdown().await;
}

/// GIFs of the library, read in the database of `data`.
fn gifs_in_database(data: &Path) -> i64 {
    let database = rusqlite::Connection::open(data.join("disvoice.sqlite")).unwrap();
    let count = "SELECT COUNT(*) FROM gifs";
    database.query_row(count, [], |row| row.get(0)).unwrap()
}

/// A stop during a long sweep comes between two files: the sweep goes no
/// further once the server is stopped.
#[tokio::test]
async fn a_stop_cuts_a_long_sweep() {
    const FILES: usize = 2000;
    let data = tempfile::tempdir().unwrap();
    for index in 0..FILES {
        drop_file(
            data.path(),
            &format!("{index:04}.gif"),
            &gif_bytes(&index.to_string()),
        );
    }
    let admin_client = Client::new();
    let server = start_server(config_with_admin(&admin_client, CHANNELS), data.path()).await;
    let mut admin = Session::open(server.local_addr(), &admin_client, "admin").await;
    for _ in 0..500 {
        if !fetch_page(&mut admin, None, None)
            .await
            .unwrap()
            .items
            .is_empty()
        {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    drop(admin);
    server.shutdown().await;
    let after_stop = gifs_in_database(data.path());
    assert!(after_stop > 0, "the sweep had started");
    assert!(after_stop < FILES as i64, "the sweep was cut: {after_stop}");
    tokio::time::sleep(SWEEP * 5).await;
    assert_eq!(gifs_in_database(data.path()), after_stop, "nothing after");
}
