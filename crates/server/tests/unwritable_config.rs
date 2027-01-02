//! Startups with a configuration file that the server cannot write (F629): it
//! starts, says it once, and creates nothing twice. While it runs:
//! `unwritable_config_live.rs`.

mod common;
mod mirror_common;
mod support;

use common::Client;
use common::settings::OPEN_DEFAULTS;
use disvoice_protocol::{CategoryName, ChannelName, ChannelType};
use mirror_common::unwritable::{Blocked, channels, paths_apart, warnings};
use mirror_common::{Paths, channel_block, has_channel, logs, mirror_file, start_mirrored};

const MODO: &str = "[[roles]]\nname = \"Modo\"\ncolor = \"green\"\nparent = \"Membre\"\n\
    rights = [\"moderate_voice\"]\n\n";
const JEUX: &str = "# Les jeux.\n[[categories]]\nname = \"Jeux\"\n\
    [[categories.channels]]\nname = \"salon\"\ntype = \"voice\"\n";

fn pairs<'a>(list: &[(u64, &'a str)]) -> Vec<(u64, String)> {
    let owned = |(id, name): &(u64, &'a str)| (*id, (*name).to_owned());
    list.iter().map(owned).collect()
}

/// A server whose file, that it could write, describes #accueil; stopped.
async fn with_base(admin: &Client) -> Paths {
    let paths = paths_apart();
    paths.write(&mirror_file(admin, &channel_block(None, "accueil", "text")));
    start_mirrored(&paths).await.shutdown().await;
    assert!(has_channel(&paths.read(), 1));
    paths
}

/// F629, required: read-only folder, block without identifier, three startups,
/// a single channel. On a new database as on one that exists.
#[cfg(unix)]
#[tokio::test]
async fn three_startups_in_a_read_only_folder_create_a_single_channel() {
    use mirror_common::unwritable::ReadOnlyFolder;
    let admin = Client::new();
    let new = paths_apart();
    new.write(&mirror_file(&admin, ""));
    for paths in [with_base(&admin).await, new] {
        let text = paths.read() + &channel_block(None, "neuf", "text");
        paths.write(&text);
        let folder = paths.file.parent().unwrap();
        let Some(locked) = ReadOnlyFolder::new(folder) else {
            return;
        };
        let mut seen = Vec::new();
        for start in 1..=3 {
            let server = start_mirrored(&paths).await;
            seen.push(channels(&admin, &server).await);
            server.shutdown().await;
            assert_eq!(warnings(&paths), start, "once at each startup");
        }
        let neuf = seen[0].iter().filter(|(_, name)| name == "neuf");
        assert_eq!(neuf.count(), 1, "{seen:?}");
        assert!(seen.iter().all(|found| *found == seen[0]), "{seen:?}");
        assert_eq!(paths.read(), text);
        // Writable again: the identifier arrives, the comment stays.
        drop(locked);
        let server = start_mirrored(&paths).await;
        assert_eq!(channels(&admin, &server).await, seen[0]);
        server.shutdown().await;
        let written = paths.read();
        let (id, _) = seen[0].last().unwrap();
        assert!(has_channel(&written, *id), "{written}");
        assert!(written.contains("# Le canal neuf."), "{written}");
        assert_eq!(written.matches("name = \"neuf\"").count(), 1);
    }
}

/// A read-only file is not replaced, though its folder allows it.
#[cfg(unix)]
#[tokio::test]
async fn a_read_only_file_is_followed_and_left_as_it_is() {
    use mirror_common::unwritable::set_mode;
    let admin = Client::new();
    let paths = with_base(&admin).await;
    let text = paths.read() + &channel_block(None, "neuf", "text");
    paths.write(&text);
    set_mode(&paths.file, 0o444);
    for start in 1..=2 {
        let server = start_mirrored(&paths).await;
        let expected = pairs(&[(1, "accueil"), (2, "neuf")]);
        assert_eq!(channels(&admin, &server).await, expected);
        server.shutdown().await;
        assert_eq!(warnings(&paths), start);
    }
    assert_eq!(paths.read(), text);
    let names = std::fs::read_dir(paths.file.parent().unwrap()).unwrap();
    assert_eq!(names.count(), 1, "nothing left next to it");
}

/// The warning names the file, its folder, and what to do.
#[tokio::test]
async fn the_warning_says_what_to_do() {
    let admin = Client::new();
    let paths = with_base(&admin).await;
    let _blocked = Blocked::new(&paths);
    paths.write(&(paths.read() + &channel_block(None, "neuf", "text")));
    start_mirrored(&paths).await.shutdown().await;
    let (file, folder) = (paths.file.display(), paths.file.parent().unwrap());
    let logs = logs();
    let said = format!("{file} cannot be written");
    let line = logs.lines().find(|line| line.contains(&said)).unwrap();
    let folder = format!("write in the folder {} ", folder.display());
    assert!(line.contains(&folder), "{line}");
    assert!(line.contains("mount the whole folder"), "{line}");
}

/// Roles, categories and their channels are not created twice either, and stay
/// followed: the block edited between two startups changes its own channel.
#[tokio::test]
async fn every_block_without_identifier_is_recognized() {
    let admin = Client::new();
    let paths = paths_apart();
    let text = mirror_file(&admin, &(channel_block(None, "accueil", "text") + JEUX));
    // « Modo », second role of the file.
    let with_role = OPEN_DEFAULTS.replacen(
        "[[roles]]\nid = 4",
        &format!("{MODO}{}", "[[roles]]\nid = 4"),
        1,
    );
    let text = text.replace(OPEN_DEFAULTS, &with_role);
    paths.write(&text);
    let blocked = Blocked::new(&paths);
    let mut states = Vec::new();
    for _ in 0..3 {
        let server = start_mirrored(&paths).await;
        let chief = admin.connect(server.local_addr(), "chef", None).await;
        states.push(chief.unwrap().get_config().await.unwrap().toml);
        server.shutdown().await;
    }
    for block in ["name = \"Modo\"", "name = \"Jeux\"", "name = \"salon\""] {
        assert_eq!(states[0].as_str().matches(block).count(), 1, "{block}");
    }
    assert!(states.iter().all(|state| *state == states[0]));

    paths.write(&text.replace("name = \"salon\"", "name = \"salon\"\nview = [\"Modo\"]"));
    blocked.lift();
    let server = start_mirrored(&paths).await;
    let expected = pairs(&[(1, "accueil"), (2, "salon")]);
    assert_eq!(channels(&admin, &server).await, expected);
    server.shutdown().await;
    let written = paths.read();
    assert!(written.contains("# Les jeux."), "{written}");
    for line in ["id = 5", "view = [\"Modo\"]", "name = \"Jeux\""] {
        assert_eq!(
            written.lines().filter(|l| *l == line).count(),
            1,
            "{line}:\n{written}"
        );
    }
}

/// What the clients change while the file cannot be written is neither lost nor
/// undone by what the file still says, then arrives there.
#[tokio::test]
async fn changes_of_the_clients_survive_the_startups() {
    let admin = Client::new();
    let paths = with_base(&admin).await;
    let blocks = channel_block(None, "neuf", "text") + &channel_block(None, "court", "text");
    let text = paths.read() + &blocks;
    paths.write(&text);
    let blocked = Blocked::new(&paths);
    let server = start_mirrored(&paths).await;
    let mut chief = admin
        .connect(server.local_addr(), "chef", None)
        .await
        .unwrap();
    let id = |id| disvoice_protocol::ChannelId::new(id).unwrap();
    let name = |name| ChannelName::new(name).unwrap();
    chief.rename_channel(id(1), name("hall")).await.unwrap();
    chief.rename_channel(id(2), name("vieux")).await.unwrap();
    chief.delete_channel(id(3)).await.unwrap();
    chief
        .create_channel(None, name("client"), ChannelType::Text)
        .await
        .unwrap();
    chief
        .create_category(CategoryName::new("Salons").unwrap())
        .await
        .unwrap();
    drop(chief);
    server.shutdown().await;
    assert_eq!(warnings(&paths), 1, "once, whatever changes");

    // The database gives the identifier of the deleted channel again.
    let expected = pairs(&[(1, "hall"), (2, "vieux"), (3, "client")]);
    for _ in 0..2 {
        let server = start_mirrored(&paths).await;
        assert_eq!(channels(&admin, &server).await, expected);
        server.shutdown().await;
    }
    assert_eq!(paths.read(), text);
    // Edited meanwhile, the block of the deleted channel taken out.
    let text = text.replace(&channel_block(None, "court", "text"), "# Une note.\n");
    paths.write(&text.replace("max_users = 20", "max_users = 30"));
    blocked.lift();
    let server = start_mirrored(&paths).await;
    assert_eq!(channels(&admin, &server).await, expected);
    server.shutdown().await;
    let written = paths.read();
    for line in [
        "name = \"hall\"",
        "name = \"vieux\"",
        "name = \"client\"",
        "max_users = 30",
        "# Le canal neuf.",
        "name = \"Salons\"",
        "# Notes de l'admin, à garder.",
    ] {
        assert!(written.contains(line), "{line}:\n{written}");
    }
    assert!(!written.contains("name = \"court\""), "{written}");
}

/// No file, and no way to write one: the server starts on the default file, then
/// on its database. A file put there by hand afterwards, without identifier,
/// deletes and creates nothing that exists.
#[tokio::test]
async fn a_missing_file_that_cannot_be_written_does_not_stop_the_server() {
    let admin = Client::new();
    let paths = with_base(&admin).await;
    std::fs::remove_file(&paths.file).unwrap();
    let _blocked = Blocked::new(&paths);
    for start in 1..=2 {
        let server = start_mirrored(&paths).await;
        assert_eq!(channels(&admin, &server).await, pairs(&[(1, "accueil")]));
        server.shutdown().await;
        assert!(!paths.file.exists());
        assert_eq!(warnings(&paths), start);
    }
    let blocks = channel_block(None, "accueil", "text") + &channel_block(None, "neuf", "text");
    paths.write(&mirror_file(&admin, &blocks));
    for _ in 0..2 {
        let server = start_mirrored(&paths).await;
        let expected = pairs(&[(1, "accueil"), (2, "neuf")]);
        assert_eq!(channels(&admin, &server).await, expected);
        server.shutdown().await;
    }
    assert_eq!(paths.backups(), 0, "nothing deleted");
}

/// A file of an older format that cannot be replaced is left as it is.
#[tokio::test]
async fn an_older_file_that_cannot_be_replaced_does_not_stop_the_server() {
    let admin = Client::new();
    let paths = with_base(&admin).await;
    let old = include_str!("frozen/betas/0.14.0-beta.1.toml")
        .replace("websocket_port = 7443", "websocket_port = 0")
        .replace("audio_port = 7444", "audio_port = 0")
        .replace("bind_address = \"0.0.0.0\"", "bind_address = \"127.0.0.1\"");
    paths.write(&old);
    let blocked = Blocked::new(&paths);
    for start in 1..=2 {
        let server = start_mirrored(&paths).await;
        assert_eq!(channels(&admin, &server).await, pairs(&[(1, "accueil")]));
        server.shutdown().await;
        assert_eq!(paths.read(), old);
        assert_eq!(warnings(&paths), start);
    }
    blocked.lift();
    start_mirrored(&paths).await.shutdown().await;
    let written = paths.read();
    assert!(written.contains("config_version = 3"), "{written}");
    assert!(written.contains("name = \"accueil\""), "{written}");
}

/// Read-only itself, an older file is not copied aside either: the copy would be
/// read-only too, and would prevent the conversion once the file is writable.
#[cfg(unix)]
#[tokio::test]
async fn a_read_only_older_file_is_converted_once_writable() {
    use mirror_common::unwritable::set_mode;
    let admin = Client::new();
    let paths = with_base(&admin).await;
    let old = include_str!("frozen/betas/0.14.0-beta.1.toml")
        .replace("websocket_port = 7443", "websocket_port = 0")
        .replace("audio_port = 7444", "audio_port = 0")
        .replace("bind_address = \"0.0.0.0\"", "bind_address = \"127.0.0.1\"");
    paths.write(&old);
    set_mode(&paths.file, 0o444);
    start_mirrored(&paths).await.shutdown().await;
    assert_eq!(paths.read(), old);
    set_mode(&paths.file, 0o644);
    start_mirrored(&paths).await.shutdown().await;
    let aside = paths.file.with_file_name("disvoice.toml.v2");
    assert_eq!(std::fs::read_to_string(aside).unwrap(), old);
    assert!(paths.read().contains("config_version = 3"));
}
