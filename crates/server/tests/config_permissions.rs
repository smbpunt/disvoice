//! The configuration file, written again by the server, stays as its admin put
//! it: its permissions, and the link that leads to it. What the server keeps of
//! its content is not open to more people.
#![cfg(unix)]

mod common;
mod mirror_common;
mod support;

use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::Path;

use common::Client;
use disvoice_server::StartError;
use mirror_common::unwritable::{channels, paths_apart, set_mode, warnings};
use mirror_common::{
    Paths, channel_block, has_channel, log_until, mirror_file, start_mirrored, try_start,
};

fn mode(path: &Path) -> u32 {
    std::fs::metadata(path).unwrap().permissions().mode() & 0o777
}

/// A file whose channel has no identifier yet: the startup writes it.
fn to_complete(admin: &Client) -> String {
    mirror_file(admin, &channel_block(None, "accueil", "text"))
}

/// A file reserved to its admin stays so, and the last synchronized version,
/// with the same content, is reserved too: new, or left open by an older server.
#[tokio::test]
async fn a_reserved_file_stays_reserved() {
    let admin = Client::new();
    let paths = paths_apart();
    let synced = paths.data.join("disvoice.synced.toml");
    paths.write(&to_complete(&admin));
    set_mode(&paths.file, 0o600);
    start_mirrored(&paths).await.shutdown().await;
    assert!(has_channel(&paths.read(), 1), "written by the server");
    assert_eq!(mode(&paths.file), 0o600);
    assert_eq!(mode(&synced), 0o600);

    // Nothing to write this time.
    set_mode(&synced, 0o644);
    start_mirrored(&paths).await.shutdown().await;
    assert_eq!(mode(&synced), 0o600);

    paths.write(&(paths.read() + &channel_block(None, "neuf", "text")));
    start_mirrored(&paths).await.shutdown().await;
    assert!(has_channel(&paths.read(), 2));
    assert_eq!((mode(&paths.file), mode(&synced)), (0o600, 0o600));
}

/// The copy of a file of an older format is as reserved as the file, even in
/// the place of one that was not.
#[tokio::test]
async fn the_copy_of_an_older_file_is_as_reserved() {
    let admin = Client::new();
    let paths = paths_apart();
    paths.write(&to_complete(&admin));
    start_mirrored(&paths).await.shutdown().await;
    let old = include_str!("frozen/betas/0.14.0-beta.1.toml")
        .replace("websocket_port = 7443", "websocket_port = 0")
        .replace("audio_port = 7444", "audio_port = 0")
        .replace("bind_address = \"0.0.0.0\"", "bind_address = \"127.0.0.1\"");
    paths.write(&old);
    set_mode(&paths.file, 0o600);
    let aside = paths.file.with_file_name("disvoice.toml.v2");
    std::fs::write(&aside, "").unwrap();
    set_mode(&aside, 0o644);
    start_mirrored(&paths).await.shutdown().await;
    assert!(paths.read().contains("config_version = 3"));
    assert_eq!(std::fs::read_to_string(&aside).unwrap(), old);
    assert_eq!((mode(&paths.file), mode(&aside)), (0o600, 0o600));
}

/// Paths whose configuration file is a link to `target`, as it is written there.
fn linked(target: &str) -> Paths {
    let paths = paths_apart();
    symlink(target, &paths.file).unwrap();
    paths
}

fn is_link(paths: &Paths) -> bool {
    std::fs::symlink_metadata(&paths.file).unwrap().is_symlink()
}

/// The file that the link leads to is the one replaced, in its own folder.
#[tokio::test]
async fn a_link_stays_a_link() {
    let admin = Client::new();
    let paths = linked("../kept/real.toml");
    let kept = paths.dir.path().join("kept");
    std::fs::create_dir(&kept).unwrap();
    paths.write(&to_complete(&admin));
    set_mode(&kept.join("real.toml"), 0o640);
    start_mirrored(&paths).await.shutdown().await;
    assert!(is_link(&paths));
    let text = std::fs::read_to_string(kept.join("real.toml")).unwrap();
    assert!(has_channel(&text, 1), "{text}");
    assert_eq!(mode(&kept.join("real.toml")), 0o640);
    for folder in [kept.as_path(), paths.file.parent().unwrap()] {
        assert_eq!(std::fs::read_dir(folder).unwrap().count(), 1);
    }
}

/// Nothing is put in the place of a broken link: the server runs on its
/// database, and says which link is broken.
#[tokio::test]
async fn a_broken_link_is_told_and_left() {
    let admin = Client::new();
    let paths = linked("gone.toml");
    paths.write(&to_complete(&admin));
    start_mirrored(&paths).await.shutdown().await;
    std::fs::remove_file(paths.file.with_file_name("gone.toml")).unwrap();
    let server = start_mirrored(&paths).await;
    assert_eq!(channels(&admin, &server).await.len(), 1);
    server.shutdown().await;
    assert!(is_link(&paths));
    assert!(!paths.file.exists());
    assert_eq!(warnings(&paths), 1);
    let said = format!("{} cannot be written", paths.file.display());
    let line = log_until(|line| line.contains(&said)).await;
    assert!(
        line.contains("link to a file that does not exist"),
        "{line}"
    );
}

/// Links that lead to each other: the refusal names the file.
#[tokio::test]
async fn a_loop_of_links_stops_the_startup() {
    let paths = linked("other.toml");
    symlink("disvoice.toml", paths.file.with_file_name("other.toml")).unwrap();
    let Err(StartError::Config(error)) = try_start(&paths, None).await else {
        panic!("refusal of the file expected");
    };
    let file = paths.file.display().to_string();
    assert!(error.contains(&file), "{error}");
    assert!(error.contains("symbolic links"), "{error}");
    assert!(is_link(&paths));
    assert!(!paths.data.exists(), "nothing written");
}
