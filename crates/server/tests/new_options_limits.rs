//! New options of the configuration file (F627) when something is missing or
//! goes wrong: no last synchronized version, an invalid file, one that cannot be
//! written (F629).

mod common;
mod mirror_common;
mod support;

use common::Client;
use common::settings::{Whom, allow, set};
use disvoice_client_core::Connection;
use disvoice_protocol::{ChannelAction, SettingsScope};
use disvoice_server::{RunningServer, StartError};
use mirror_common::options::{
    Name, added_lines, annotated, left_by_an_older_server, option, options_of, synced, told,
    without, written,
};
use mirror_common::unwritable::{Blocked, paths_apart, warnings};
use mirror_common::{Paths, log_until, mirror_file, start_mirrored, try_start};

/// Options missing from both files of `paths`, and the file as it is then.
fn older(paths: &Paths, names: &[&str]) -> (Vec<Name>, String) {
    let names: Vec<Name> = names.iter().map(|name| option(name)).collect();
    let text = names
        .iter()
        .fold(paths.read(), |text, name| without(&text, name));
    left_by_an_older_server(paths, &text);
    (names, text)
}

async fn chief(admin: &Client, server: &RunningServer) -> Connection {
    let session = admin.connect(server.local_addr(), "chef", None).await;
    session.expect("connection")
}

/// Starts and stops the server; its configuration meanwhile.
async fn run(admin: &Client, paths: &Paths) -> String {
    let server = start_mirrored(paths).await;
    let config = chief(admin, &server).await.get_config().await.unwrap();
    server.shutdown().await;
    config.toml.as_str().to_owned()
}

/// Without a last synchronized version, or with one that cannot be read, the
/// database is right: what the file does not say comes from there, a line of
/// `[defaults]` too, and nothing opens.
#[tokio::test]
async fn without_synchronized_version_the_database_completes_the_file() {
    let admin = Client::new();
    let paths = annotated(&admin).await;
    let (full, state) = (paths.read(), run(&admin, &paths).await);
    let broken = [
        None,
        Some("config_version = 3\nname = "),
        Some("#disvoice-synced {}\n"),
    ];
    for record in broken {
        paths.write(&full);
        let (_, text) = older(
            &paths,
            &["defaults.send_files", "profile.photos", "max_users"],
        );
        match record {
            Some(record) => std::fs::write(synced(&paths), record).unwrap(),
            None => std::fs::remove_file(synced(&paths)).unwrap(),
        }
        assert_eq!(run(&admin, &paths).await, state, "{record:?}");
        assert_eq!(options_of(&paths.read()), options_of(&full), "{record:?}");
        added_lines(&text, &paths.read());
        let after = written(&paths);
        assert_eq!(run(&admin, &paths).await, state);
        assert!(written(&paths) == after, "written again");
    }
    assert_eq!(told(&paths).len(), broken.len());
}

/// `text` whose two ports are the same, which no server accepts, and the line
/// of the second one.
fn with_same_ports(text: &str) -> (String, usize) {
    let text = text
        .replace("websocket_port = 0", "websocket_port = 9000")
        .replace("audio_port = 0", "audio_port = 9000");
    let line = text
        .lines()
        .position(|line| line.starts_with("audio_port = 9000"));
    let line = line.unwrap() + 1;
    (text, line)
}

/// Without a last synchronized version, what the file says wrong of its network
/// is said of the file, on its line, and not of the database.
#[tokio::test]
async fn a_wrong_network_is_refused_as_that_of_the_file() {
    let admin = Client::new();
    let paths = annotated(&admin).await;
    let (wrong, line) = with_same_ports(&paths.read());
    for record in [None, Some("config_version = 3\nname = ")] {
        paths.write(&wrong);
        match record {
            Some(record) => std::fs::write(synced(&paths), record).unwrap(),
            None => std::fs::remove_file(synced(&paths)).unwrap(),
        }
        let refused = try_start(&paths, None).await.err().unwrap();
        let said = refused.to_string();
        assert!(matches!(refused, StartError::Config(_)), "{said}");
        for expected in [
            "invalid configuration file",
            &format!("ligne {line} : websocket_port et audio_port"),
        ] {
            assert!(said.contains(expected), "{expected}: {said}");
        }
        assert!(!said.contains("in the database"), "{said}");
        assert_eq!(paths.read(), wrong);
    }
}

/// A last synchronized version whose network is wrong is an unreadable one: it
/// does not stop the server, whose file is completed from the database.
#[tokio::test]
async fn a_synchronized_version_with_a_wrong_network_is_ignored() {
    let admin = Client::new();
    let paths = annotated(&admin).await;
    let (full, state) = (paths.read(), run(&admin, &paths).await);
    let (_, text) = older(&paths, &["defaults.send_files", "profile.photos"]);
    std::fs::write(synced(&paths), with_same_ports(&text).0).unwrap();
    assert_eq!(run(&admin, &paths).await, state);
    assert_eq!(options_of(&paths.read()), options_of(&full));
    added_lines(&text, &paths.read());
}

/// What is wrong in the database itself still stops the server, and is said of
/// it, whether or not there is a last synchronized version.
#[tokio::test]
async fn a_damaged_database_is_still_said() {
    let paths = annotated(&Client::new()).await;
    let database = rusqlite::Connection::open(paths.data.join("disvoice.sqlite")).unwrap();
    let damage = "PRAGMA ignore_check_constraints = ON; UPDATE settings SET default_history = 'x';";
    database.execute_batch(damage).unwrap();
    database.close().unwrap();
    let text = paths.read();
    for _ in 0..2 {
        let error = try_start(&paths, None).await.err().unwrap().to_string();
        assert!(error.contains("invalid data in the database"), "{error}");
        assert_eq!(paths.read(), text);
        let _ = std::fs::remove_file(synced(&paths));
    }
}

/// An invalid file is left as it is, and its error is said where the admin reads
/// it. Once corrected, while the server runs, it is applied and completed.
#[tokio::test]
async fn an_invalid_file_is_completed_once_corrected() {
    let admin = Client::new();
    let paths = annotated(&admin).await;
    let (full, state) = (paths.read(), run(&admin, &paths).await);
    let (_, text) = older(&paths, &["server_photo", "defaults.launch"]);
    let invalid = text.replace("bitrate_kbps = 128", "bitrate_kbps = 1");
    paths.write(&invalid);
    let server = start_mirrored(&paths).await;
    let now = chief(&admin, &server).await.get_config().await.unwrap();
    assert_eq!(now.toml.as_str(), state);
    assert_eq!(paths.read(), invalid);
    let wrong = invalid
        .lines()
        .position(|line| line.starts_with("bitrate_kbps = 1 "));
    let said = format!("ligne {} :", wrong.unwrap() + 1);
    let file = format!("{} invalid", paths.file.display());
    log_until(|line| line.contains(&file) && line.contains(&said)).await;

    paths.write(&text.replace("bitrate_kbps = 128", "bitrate_kbps = 64"));
    let written = paths.file_until(|text| text.contains("\nlaunch = ")).await;
    assert_eq!(options_of(&written), options_of(&full));
    assert!(
        written.contains("bitrate_kbps = 64   # le seul"),
        "{written}"
    );
    server.shutdown().await;
    assert_eq!(told(&paths), ["server_photo, defaults.launch"]);
}

/// F629: in a folder that cannot be written, the server starts again and again
/// as its database says. Once it can, the options arrive, each once.
#[cfg(unix)]
#[tokio::test]
async fn options_wait_for_a_folder_that_can_be_written() {
    use mirror_common::unwritable::ReadOnlyFolder;
    let admin = Client::new();
    let paths = annotated(&admin).await;
    let (full, state) = (paths.read(), run(&admin, &paths).await);
    let (_, text) = older(&paths, &["defaults.launch", "profile.photos", "max_users"]);
    let Some(locked) = ReadOnlyFolder::new(paths.file.parent().unwrap()) else {
        return;
    };
    for start in 1..=3 {
        assert_eq!(run(&admin, &paths).await, state);
        assert_eq!((paths.read(), warnings(&paths)), (text.clone(), start));
    }
    assert!(told(&paths).is_empty());
    drop(locked);
    for _ in 0..2 {
        assert_eq!(run(&admin, &paths).await, state);
        assert_eq!(options_of(&paths.read()), options_of(&full));
    }
    added_lines(&text, &paths.read());
    assert_eq!(told(&paths), ["max_users, defaults.launch, profile.photos"]);
}

/// F629: meanwhile, a client changes an option that the file does not have, and
/// the admin edits the file, which still does not have it, then takes another
/// line out. The server running writes it all as soon as it can.
#[tokio::test]
async fn a_file_that_waits_for_its_options_is_still_followed() {
    let admin = Client::new();
    let paths = annotated(&admin).await;
    let (_, text) = older(&paths, &["defaults.launch", "profile.photos"]);
    let blocked = Blocked::new(&paths);
    let server = start_mirrored(&paths).await;
    let mut session = chief(&admin, &server).await;
    let launch = allow(ChannelAction::Launch, Whom::Admins);
    let request = set(SettingsScope::Server, launch);
    session.send(request).await.unwrap();
    // Answered after it: it is done.
    session.get_config().await.unwrap();
    drop(session);
    let links = option("profile.links");
    let edited = without(&text, &links).replace("max_users = 12", "max_users = 13");
    paths.write(&edited);
    log_until(|line| line.contains("de 12 à 13")).await;
    server.shutdown().await;
    assert_eq!(paths.read(), edited);

    for round in 0..2 {
        let server = start_mirrored(&paths).await;
        let config = chief(&admin, &server).await.get_config().await.unwrap();
        let state = options_of(config.toml.as_str());
        let value = |name: &str| state[&option(name)].as_str();
        assert_eq!((value("defaults.launch"), value("max_users")), ("[]", "13"));
        assert_eq!(
            (value("profile.photos"), value("profile.links")),
            ("false", "true")
        );
        if round == 1 {
            blocked.lift();
            let written = paths
                .file_until(|text| text.contains("\nlaunch = []"))
                .await;
            assert!(written.contains("\nphotos = false\n"), "{written}");
            assert!(!options_of(&written).contains_key(&links), "{written}");
            server.shutdown().await;
            break;
        }
        server.shutdown().await;
    }
    assert_eq!(told(&paths), ["defaults.launch, profile.photos"]);
}

/// Stopped after having completed the file, before having noted it: the next
/// startup recognizes what was written, adds nothing, and still knows which line
/// the admin had taken out.
#[tokio::test]
async fn stopped_just_after_the_addition_adds_nothing_more() {
    let admin = Client::new();
    let paths = annotated(&admin).await;
    let links = option("profile.links");
    paths.write(&without(&paths.read(), &links));
    run(&admin, &paths).await;
    let launch = option("defaults.launch");
    let record = std::fs::read_to_string(synced(&paths)).unwrap();
    std::fs::write(synced(&paths), without(&record, &launch)).unwrap();
    paths.write(&without(&paths.read(), &launch));
    let blocked = Blocked::new(&paths);
    let state = run(&admin, &paths).await;
    let announced = std::fs::read(synced(&paths)).unwrap();
    blocked.lift();
    assert_eq!(run(&admin, &paths).await, state);
    let after = written(&paths);

    std::fs::write(synced(&paths), announced).unwrap();
    assert_eq!(run(&admin, &paths).await, state);
    assert!(written(&paths)[0] == after[0], "written again");
    assert_eq!(std::fs::read(synced(&paths)).unwrap(), after[1].0);
    assert_eq!(told(&paths), ["defaults.launch"]);
    assert!(!options_of(&paths.read()).contains_key(&links));
}

/// The file of a first startup, written by hand with nothing but what is
/// required, is completed then; the next startups write nothing.
#[tokio::test]
async fn a_short_file_is_completed_at_the_first_startup() {
    let admin = Client::new();
    let paths = paths_apart();
    let text = mirror_file(&admin, "");
    paths.write(&text);
    let server = start_mirrored(&paths).await;
    server.shutdown().await;
    added_lines(&text, &paths.read());
    let options = options_of(&paths.read());
    assert_eq!(options[&option("storage.alert_percent")], "80");
    assert_eq!(told(&paths).len(), 1);
    // `common::open` gives a right beside the first startup.
    run(&admin, &paths).await;
    let after = written(&paths);
    run(&admin, &paths).await;
    assert!(written(&paths) == after, "written again");
}

/// The file disappears, with no way to write another one, then its admin puts it
/// back: it still receives the options that it waited for, and the line taken
/// out of it meanwhile keeps its meaning.
#[tokio::test]
async fn a_file_put_back_still_receives_its_options() {
    let admin = Client::new();
    let paths = annotated(&admin).await;
    let state = run(&admin, &paths).await;
    let (_, text) = older(&paths, &["defaults.launch", "profile.photos"]);
    let blocked = Blocked::new(&paths);
    assert_eq!(run(&admin, &paths).await, state);
    std::fs::remove_file(&paths.file).unwrap();
    for _ in 0..2 {
        assert_eq!(run(&admin, &paths).await, state);
    }
    let links = option("profile.links");
    let text = without(&text, &links);
    paths.write(&text);
    blocked.lift();
    let now = options_of(&run(&admin, &paths).await);
    assert_eq!(now[&option("profile.photos")], "false");
    assert_eq!(now[&links], "true");
    assert!(!options_of(&paths.read()).contains_key(&links));
    added_lines(&text, &paths.read());
    assert_eq!(told(&paths), ["defaults.launch, profile.photos"]);
}

/// The same while the server runs: an editor that deletes the file before it
/// writes it again does not hide the line that its admin took out.
#[tokio::test]
async fn a_line_taken_out_of_a_file_written_anew_is_taken_out() {
    let admin = Client::new();
    let paths = annotated(&admin).await;
    let (quota, text) = (option("storage.total_quota_mb"), paths.read());
    let _blocked = Blocked::new(&paths);
    let server = start_mirrored(&paths).await;
    std::fs::remove_file(&paths.file).unwrap();
    let deleted = format!("{} deleted", paths.file.display());
    log_until(|line| line.contains(&deleted)).await;
    paths.write(&without(&text, &quota));
    log_until(|line| line.contains("quota total 500 Mio → aucun")).await;
    let config = chief(&admin, &server).await.get_config().await.unwrap();
    assert!(!options_of(config.toml.as_str()).contains_key(&quota));
    server.shutdown().await;
}

/// What only the database refuses is located in the file as its admin reads it,
/// without the options that it waits for.
#[tokio::test]
async fn a_refusal_is_located_in_the_file_that_waits() {
    let admin = Client::new();
    let paths = annotated(&admin).await;
    let (_, text) = older(&paths, &["server_photo", "defaults.launch"]);
    let _blocked = Blocked::new(&paths);
    let server = start_mirrored(&paths).await;
    let mut session = chief(&admin, &server).await;
    let entree = disvoice_protocol::ChannelId::new(1).unwrap();
    session.delete_channel(entree).await.unwrap();
    drop(session);
    server.shutdown().await;
    let edited = text.replace("name = \"entrée\"", "name = \"hall\"");
    paths.write(&edited);
    start_mirrored(&paths).await.shutdown().await;
    let line = log_until(|line| line.contains("le canal 1 a été supprimé")).await;
    let mut lines = edited.lines().enumerate();
    lines.find(|(_, line)| *line == "[[channels]]");
    let id = lines.find(|(_, line)| line.starts_with("id = "));
    assert!(
        line.contains(&format!("ligne {}", id.unwrap().0 + 1)),
        "{line}"
    );
}
