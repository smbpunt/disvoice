//! Server stopped between its database and its configuration file (F629): the
//! next startup finds out what was done, and does not do it again. Each stop is
//! played by putting back the files as it leaves them.

mod common;
mod mirror_common;
mod support;

use common::Client;
use disvoice_protocol::{ChannelName, ChannelType};
use mirror_common::unwritable::{Blocked, channels, paths_apart, warnings};
use mirror_common::{Paths, channel_block, has_channel, logs, mirror_file, start_mirrored};

const JEUX: &str = "[[categories]]\nname = \"Jeux\"\n\
    [[categories.channels]]\nname = \"salon\"\ntype = \"voice\"\nview = [\"Membre\"]\n";

async fn with_base(admin: &Client) -> Paths {
    let paths = paths_apart();
    paths.write(&mirror_file(admin, &channel_block(None, "accueil", "text")));
    start_mirrored(&paths).await.shutdown().await;
    paths
}

fn synced(paths: &Paths) -> std::path::PathBuf {
    paths.data.join("disvoice.synced.toml")
}

/// Stopped after the database, before the last synchronized version and the
/// file: both are as before. The second block of the same name was wanted, and
/// is the one created.
#[tokio::test]
async fn stopped_just_after_the_database_creates_nothing_twice() {
    let admin = Client::new();
    let paths = with_base(&admin).await;
    let before = std::fs::read(synced(&paths)).unwrap();
    let edited = paths.read() + &channel_block(None, "accueil", "text") + JEUX;
    paths.write(&edited);
    let server = start_mirrored(&paths).await;
    let created = channels(&admin, &server).await;
    assert_eq!(created.len(), 3, "{created:?}");
    server.shutdown().await;
    let written = paths.read();

    std::fs::write(synced(&paths), before).unwrap();
    paths.write(&edited);
    let server = start_mirrored(&paths).await;
    assert_eq!(channels(&admin, &server).await, created);
    server.shutdown().await;
    assert_eq!(paths.read(), written);
}

/// The same, for a block removed: its channel is already deleted, which does not
/// make the file invalid.
#[tokio::test]
async fn stopped_just_after_a_deletion_still_follows_the_file() {
    let admin = Client::new();
    let paths = with_base(&admin).await;
    let text = paths.read();
    paths.write(&(text.clone() + &channel_block(None, "court", "text")));
    start_mirrored(&paths).await.shutdown().await;
    let before = std::fs::read(synced(&paths)).unwrap();
    for _ in 0..2 {
        std::fs::write(synced(&paths), &before).unwrap();
        paths.write(&text);
        let server = start_mirrored(&paths).await;
        assert_eq!(channels(&admin, &server).await.len(), 1);
        server.shutdown().await;
        assert_eq!(paths.read(), text);
    }
    assert_eq!(paths.backups(), 1, "deleted once");
    let refused = format!("{} invalid", paths.file.display());
    assert!(!logs().contains(&refused), "{}", logs());
}

/// Stopped after the file, before having noted that it was written: it names a
/// channel that the last synchronized version does not have, and is its own.
#[tokio::test]
async fn stopped_just_after_the_file_recognizes_what_it_wrote() {
    let admin = Client::new();
    let paths = with_base(&admin).await;
    paths.write(&(paths.read() + &channel_block(None, "neuf", "text")));
    let blocked = Blocked::new(&paths);
    let server = start_mirrored(&paths).await;
    let mut chief = admin
        .connect(server.local_addr(), "chef", None)
        .await
        .unwrap();
    let name = ChannelName::new("client").unwrap();
    chief
        .create_channel(None, name, ChannelType::Text)
        .await
        .unwrap();
    drop(chief);
    server.shutdown().await;
    let announced = std::fs::read(synced(&paths)).unwrap();
    blocked.lift();
    let server = start_mirrored(&paths).await;
    let expected = channels(&admin, &server).await;
    assert_eq!(expected.len(), 3, "{expected:?}");
    server.shutdown().await;
    let written = paths.read();
    assert!(has_channel(&written, 3), "{written}");

    std::fs::write(synced(&paths), announced).unwrap();
    let server = start_mirrored(&paths).await;
    assert_eq!(channels(&admin, &server).await, expected);
    server.shutdown().await;
    assert_eq!(paths.read(), written);
    assert_eq!(std::fs::read_to_string(synced(&paths)).unwrap(), written);
    assert_eq!(warnings(&paths), 1);
    let refused = format!("{} invalid", paths.file.display());
    assert!(!logs().contains(&refused), "{}", logs());
}

/// First startup stopped before any synchronized version: the database is
/// right, and the blocks of the file are its channels. Twice, the file not being
/// writable either.
#[tokio::test]
async fn stopped_during_the_first_startup_creates_nothing_twice() {
    let admin = Client::new();
    let paths = paths_apart();
    let text = mirror_file(&admin, &(channel_block(None, "accueil", "text") + JEUX));
    paths.write(&text);
    let _blocked = Blocked::new(&paths);
    let server = start_mirrored(&paths).await;
    let created = channels(&admin, &server).await;
    assert_eq!(created.len(), 2, "{created:?}");
    server.shutdown().await;
    std::fs::remove_file(synced(&paths)).unwrap();
    for _ in 0..2 {
        let server = start_mirrored(&paths).await;
        assert_eq!(channels(&admin, &server).await, created);
        server.shutdown().await;
    }
    assert_eq!(paths.read(), text);
}

/// The last synchronized version is lost, and the file has blocks that the
/// database does not: the server starts, and does not write them twice.
#[tokio::test]
async fn without_synchronized_version_new_blocks_do_not_stop_the_server() {
    let admin = Client::new();
    let paths = with_base(&admin).await;
    let role = "[[roles]]\nname = \"Modo\"\ncolor = \"green\"\nparent = \"Membre\"\n\
        rights = []\n\n[[roles]]\nkind = \"visitor\"";
    let text = paths.read().replace("[[roles]]\nkind = \"visitor\"", role);
    paths.write(&(text + &channel_block(None, "neuf", "text")));
    std::fs::remove_file(synced(&paths)).unwrap();
    let server = start_mirrored(&paths).await;
    assert_eq!(channels(&admin, &server).await.len(), 1);
    server.shutdown().await;
    for block in ["name = \"neuf\"", "name = \"Modo\""] {
        assert_eq!(paths.read().matches(block).count(), 1, "{}", paths.read());
    }
}
