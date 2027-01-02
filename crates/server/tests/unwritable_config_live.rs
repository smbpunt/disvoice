//! Configuration file that the server cannot write while it runs (F629): still
//! followed, without creating anything twice, and brought up to date once it can
//! be written.

mod common;
mod mirror_common;
mod support;

use common::Client;
use disvoice_client_core::Connection;
use disvoice_protocol::{ChannelId, ChannelName, ChannelType};
use disvoice_server::RunningServer;
use mirror_common::unwritable::{Blocked, channels, paths_apart, warnings};
use mirror_common::{
    Paths, SETTLE, channel_block, has_channel, layout_until, log_until, logs, mirror_file, names,
    start_mirrored,
};

/// Server that wrote the identifier of #accueil, then cannot write any more, and
/// the session of its admin.
async fn blocked(admin: &Client) -> (Paths, RunningServer, Connection, Blocked) {
    let paths = paths_apart();
    paths.write(&mirror_file(admin, &channel_block(None, "accueil", "text")));
    let server = start_mirrored(&paths).await;
    let chief = admin.connect(server.local_addr(), "chef", None).await;
    let blocked = Blocked::new(&paths);
    (paths, server, chief.unwrap(), blocked)
}

fn ids(channels: &[(u64, String)]) -> Vec<u64> {
    channels.iter().map(|(id, _)| *id).collect()
}

/// Edit after edit, a block without identifier stays the same channel; a second
/// one of the same name is another channel, created once.
#[tokio::test]
async fn edits_of_the_file_create_nothing_twice() {
    let admin = Client::new();
    let (paths, server, mut chief, _blocked) = blocked(&admin).await;
    let base = paths.read();
    let neuf = channel_block(None, "neuf", "text");
    paths.write(&format!("{base}{neuf}"));
    layout_until(&mut chief, |channels| names(channels).contains(&"neuf")).await;
    // A comment, a setting, then another channel.
    paths.write(&format!("# Une note.\n{base}{neuf}"));
    tokio::time::sleep(SETTLE).await;
    let closed = format!("{base}{neuf}view = []\n");
    paths.write(&closed);
    tokio::time::sleep(SETTLE).await;
    let state = chief.get_config().await.unwrap().toml;
    let count = |text: &str| state.as_str().matches(text).count();
    assert_eq!((count("name = \"neuf\""), count("\nview = []")), (1, 1));
    assert!(has_channel(state.as_str(), 2), "{state:?}");

    let twice = closed + &neuf;
    paths.write(&twice);
    layout_until(&mut chief, |channels| channels.len() == 3).await;
    paths.write(&format!("# Une note.\n{twice}"));
    tokio::time::sleep(SETTLE).await;
    assert_eq!(ids(&channels(&admin, &server).await), [1, 2, 3]);
    drop(chief);
    server.shutdown().await;
    assert_eq!(warnings(&paths), 1, "{}", logs());

    let server = start_mirrored(&paths).await;
    assert_eq!(ids(&channels(&admin, &server).await), [1, 2, 3]);
    server.shutdown().await;
}

/// The file catches up by itself, as soon as it can, without losing what the
/// admin and the clients did meanwhile.
#[tokio::test]
async fn a_file_that_can_be_written_again_catches_up_by_itself() {
    let admin = Client::new();
    let (paths, server, mut chief, blocked) = blocked(&admin).await;
    let text = paths
        .read()
        .replace("max_users = 20", "max_users = 30 # mieux")
        + &channel_block(None, "neuf", "voice");
    paths.write(&text);
    layout_until(&mut chief, |channels| names(channels).contains(&"neuf")).await;
    let name = ChannelName::new("client").unwrap();
    chief
        .create_channel(None, name, ChannelType::Text)
        .await
        .unwrap();
    tokio::time::sleep(SETTLE).await;
    assert_eq!(paths.read(), text, "left as the admin wrote it");

    blocked.lift();
    let written = paths
        .file_until(|text| text.contains("name = \"client\""))
        .await;
    assert!(
        has_channel(&written, 2) && has_channel(&written, 3),
        "{written}"
    );
    for kept in [
        "max_users = 30 # mieux",
        "# Le canal neuf.",
        "# Notes de l'admin",
    ] {
        assert!(written.contains(kept), "{kept}:\n{written}");
    }
    let again = format!("{} can be written again", paths.file.display());
    log_until(|line| line.contains(&again)).await;
    // Followed as before, its identifiers now being there.
    paths.write(&written.replace("name = \"neuf\"", "name = \"vieux\""));
    let seen = layout_until(&mut chief, |channels| names(channels).contains(&"vieux")).await;
    assert_eq!(names(&seen), ["accueil", "vieux", "client"]);
    drop(chief);
    server.shutdown().await;
    assert_eq!(warnings(&paths), 1);
}

/// A block whose identifier was never written may have been renamed as well as
/// removed: its channel stays, and the logs say so. One whose identifier is in
/// the file is deleted, after a backup, as always (F83, F84).
#[tokio::test]
async fn a_removed_block_deletes_only_a_channel_it_identified() {
    let admin = Client::new();
    let (paths, server, mut chief, _blocked) = blocked(&admin).await;
    let base = paths.read();
    paths.write(&(base.clone() + &channel_block(None, "avant", "text")));
    layout_until(&mut chief, |channels| names(channels).contains(&"avant")).await;
    paths.write(&(base.clone() + &channel_block(None, "après", "text")));
    let seen = layout_until(&mut chief, |channels| names(channels).contains(&"après")).await;
    assert!(names(&seen).contains(&"avant"), "{seen:?}");
    let file = paths.file.display().to_string();
    log_until(|line| line.contains("« avant »") && line.contains(&file)).await;
    assert_eq!(paths.backups(), 0);
    // Put back, even changed, its block is the same channel.
    let back = channel_block(None, "après", "text") + &channel_block(None, "avant", "text");
    paths.write(&format!("{base}{back}view = []\n"));
    tokio::time::sleep(SETTLE).await;
    let state = chief.get_config().await.unwrap().toml;
    let count = |text: &str| state.as_str().matches(text).count();
    assert_eq!((count("name = \"avant\""), count("\nview = []")), (1, 1));

    let accueil = base.find("# Le canal accueil.").unwrap();
    paths.write(&(base[..accueil].to_owned() + &channel_block(None, "après", "text")));
    let gone = |channels: &[disvoice_protocol::ChannelInfo]| {
        let accueil = ChannelId::new(1).unwrap();
        !channels.iter().any(|channel| channel.id == accueil)
    };
    layout_until(&mut chief, gone).await;
    assert_eq!(paths.backups(), 1);
    drop(chief);
    server.shutdown().await;
    let server = start_mirrored(&paths).await;
    assert_eq!(ids(&channels(&admin, &server).await).len(), 2);
    server.shutdown().await;
}

/// A client deletes the last channel of the file and creates another one, which
/// gets its identifier: the block of the deleted one, removed from the file, does
/// not take the new one with it, even after a restart. Changed, it is refused.
#[tokio::test]
async fn the_block_of_a_deleted_channel_says_nothing_of_the_next_one() {
    let admin = Client::new();
    let paths = paths_apart();
    let blocks = [None, None].map(|id| channel_block(id, "court", "text"));
    paths.write(&mirror_file(&admin, &blocks.concat()));
    let server = start_mirrored(&paths).await;
    let _blocked = Blocked::new(&paths);
    let text = paths.read();
    let mut chief = admin
        .connect(server.local_addr(), "chef", None)
        .await
        .unwrap();
    chief
        .delete_channel(ChannelId::new(2).unwrap())
        .await
        .unwrap();
    tokio::time::sleep(SETTLE).await;
    let name = ChannelName::new("client").unwrap();
    chief
        .create_channel(None, name, ChannelType::Text)
        .await
        .unwrap();
    drop(chief);
    let expected = [(1, "court".to_owned()), (2, "client".to_owned())];
    assert_eq!(channels(&admin, &server).await, expected);
    server.shutdown().await;

    let server = start_mirrored(&paths).await;
    let last = text.rfind("# Le canal court.").unwrap();
    let changed = format!(
        "{}{}",
        &text[..last],
        text[last..].replace("court", "autre")
    );
    paths.write(&changed);
    let refused = format!("{} not applied", paths.file.display());
    let line = log_until(|line| line.contains(&refused)).await;
    assert!(line.contains("le canal 2 a été supprimé"), "{line}");
    assert_eq!(channels(&admin, &server).await, expected);
    paths.write(&text[..last]);
    tokio::time::sleep(SETTLE).await;
    assert_eq!(channels(&admin, &server).await, expected);
    server.shutdown().await;
    assert_eq!(paths.backups(), 0);
    let server = start_mirrored(&paths).await;
    assert_eq!(channels(&admin, &server).await, expected);
    server.shutdown().await;
}

/// The file itself cannot be replaced, in a folder that can be written: what a
/// file mounted alone in a container does.
#[cfg(target_os = "macos")]
#[tokio::test]
async fn a_file_that_cannot_be_replaced_leaves_nothing_behind() {
    let flag = |flag: &str, paths: &Paths| {
        let mut command = std::process::Command::new("/usr/bin/chflags");
        assert!(
            command
                .arg(flag)
                .arg(&paths.file)
                .status()
                .unwrap()
                .success()
        );
    };
    let admin = Client::new();
    let paths = paths_apart();
    paths.write(&mirror_file(
        &admin,
        &channel_block(None, "accueil", "text"),
    ));
    flag("uchg", &paths);
    let mut seen = Vec::new();
    for _ in 0..2 {
        let server = start_mirrored(&paths).await;
        seen.push(ids(&channels(&admin, &server).await));
        server.shutdown().await;
    }
    flag("nouchg", &paths);
    assert_eq!(seen, [[1], [1]]);
    let names = std::fs::read_dir(paths.file.parent().unwrap()).unwrap();
    assert_eq!(names.count(), 1, "no temporary file left");
}
