//! The configuration files of the published versions, on a real server of this
//! one (F632): neither a setting nor a comment is lost.

mod common;
mod files_common;
mod frozen_common;
mod mirror_common;
mod raw_common;
mod support;

use common::Client;
use disvoice_client_core::Role;
use disvoice_protocol::{
    ClientMessage, ConfigText, DeletionPolicy, Edit, FileRequest, LinkPreviewRequest,
    LinkPreviewSettingsEdit, MaxFileSize, PreviewDomain, PreviewDomains, StorageLimitsEdit,
};
use disvoice_server::{DEFAULT_CONFIG, RunningServer, ServerOptions};
use files_common::Session;
use frozen_common::{Frozen, frozen, lost, lost_lines, settings};
use mirror_common::{POLL, Paths, SETTLE, channel_block, mirror_file, try_start};

/// Format of the files that this server reads (docs/v1.16: the `0.16` changed
/// it for the roles).
const FORMAT: i64 = 3;

fn files(wanted: impl Fn(i64) -> bool) -> Vec<Frozen> {
    let mut files = frozen(".toml");
    files.retain(|file| wanted(file.format()));
    files
}

/// A server as it is installed: the one of the other tests gives a right to
/// everyone, which the file does not say.
async fn start(paths: &Paths) -> RunningServer {
    let options = ServerOptions {
        poll_interval: POLL,
        ..ServerOptions::mirrored(paths.file.clone(), paths.data.clone())
    };
    disvoice_server::start(options).await.expect("server start")
}

/// Starts on a file and gives back what the server has, written out by it.
async fn state(paths: &Paths, admin: &Client) -> String {
    let server = start(paths).await;
    let address = server.local_addr();
    let mut chief = admin.connect(address, "chef", None).await.unwrap();
    assert_eq!(chief.welcome().role(), Role::Admin);
    let state = chief.get_config().await.unwrap().toml;
    // What a change of the file would do is done.
    tokio::time::sleep(SETTLE).await;
    chief.close().await.unwrap();
    server.shutdown().await;
    state.as_str().to_owned()
}

/// Starts twice on a file: each setting and each line of it stays, and the
/// second start does not write it. What the file is then.
async fn kept(name: &str, written: &str, admin: &Client) -> String {
    let paths = Paths::new();
    paths.write(written);
    let before = settings(written);
    assert!(before.len() > 30, "{name}: {before:#?}");
    let mut known = None;
    for start in ["first", "second"] {
        let name = format!("{name}, {start} start");
        let state = state(&paths, admin).await;
        let after = paths.read();
        assert_eq!(lost_lines(written, &after), [""; 0], "{name}:\n{after}");
        for (of, text) in [("file", &after), ("server", &state)] {
            let lost = lost(&before, &settings(text));
            assert!(lost.is_empty(), "{name}, {of}: {lost:#?}\n{text}");
        }
        let date = std::fs::metadata(&paths.file).unwrap().modified().unwrap();
        let first = known.get_or_insert_with(|| (after.clone(), date));
        assert_eq!(*first, (after, date), "{name}");
    }
    known.unwrap().0
}

/// F626, F632: each file of the current format makes a new server with all of
/// its settings, and stays as its admin wrote it, line for line: the server only
/// adds to it. A restart writes nothing.
#[tokio::test]
async fn a_file_of_a_published_version_keeps_its_settings_and_its_comments() {
    let files = files(|format| format == FORMAT);
    assert!(files.len() >= 3, "{files:?}");
    for file in files {
        let admin = Client::new();
        kept(&file.name, &file.text(&admin, 0), &admin).await;
    }
}

/// F627, F632: the same for the annotated file of a server that did not have
/// some options yet: they are added in the midst of its comments.
#[tokio::test]
async fn an_annotated_file_receives_new_options_and_keeps_the_rest() {
    let file = frozen("0.17/annotated.toml").remove(0);
    let admin = Client::new();
    let whole = file.text(&admin, 0);
    let new = ["webcams_per_channel", "alert_percent", "taglines"];
    let is_new = |line: &&str| new.iter().any(|name| line.trim_start().starts_with(name));
    assert_eq!(whole.lines().filter(is_new).count(), new.len());
    let older = whole.lines().filter(|line| !is_new(line));
    let older: String = older.map(|line| format!("{line}\n")).collect();
    let after = kept(&file.name, &older, &admin).await;
    for name in new {
        let added = after.lines().filter(|line| line.starts_with(name));
        assert_eq!(added.count(), 1, "{name}:\n{after}");
    }
}

/// F80, F632: what a client changes, or what a configuration applied by one
/// changes, is written in the annotated file; every other line stays, even in the
/// same section.
#[tokio::test]
async fn a_change_from_a_client_touches_nothing_else_in_the_file() {
    let file = frozen("0.17/annotated.toml").remove(0);
    let (paths, admin) = (Paths::new(), Client::new());
    paths.write(&file.text(&admin, 0));
    let server = start(&paths).await;
    let mut chief = Session::open(server.local_addr(), &admin, "chef").await;
    let before = paths.read();

    let storage = StorageLimitsEdit {
        max_file_bytes: Edit::To(MaxFileSize::new(7 * 1_048_576).unwrap()),
        ..StorageLimitsEdit::default()
    };
    let domain = PreviewDomain::new("autre.example").unwrap();
    let previews = LinkPreviewSettingsEdit {
        blocked_domains: Edit::To(PreviewDomains::new(vec![domain]).unwrap()),
        ..LinkPreviewSettingsEdit::default()
    };
    for request in [
        ClientMessage::Files(FileRequest::SetStorageLimits(storage)),
        ClientMessage::LinkPreview(LinkPreviewRequest::SetLinkPreviewSettings(previews)),
    ] {
        assert_eq!(chief.ask(request).await.0, Ok(()));
    }
    let written = |text: &str| text.contains("= 7 ") || text.contains("= 7\n");
    let after = paths
        .file_until(|text| written(text) && text.contains("autre.example"))
        .await;
    let changed = [
        "blocked_domains = [\"pub.exemple.net\",]",
        "max_file_mb = 1.25",
    ];
    assert_eq!(lost_lines(&before, &after), changed, "{after}");
    drop(chief);

    let address = server.local_addr();
    let mut chief = admin.connect(address, "chef", None).await.unwrap();
    let state = chief.get_config().await.unwrap();
    let target = state.toml.as_str().replace("\"gray\"", "\"pink\"");
    let target = ConfigText::new(target).unwrap();
    let applied = chief.apply_config(target, state.revision, DeletionPolicy::Refuse);
    assert_eq!(applied.await.unwrap().changes.len(), 1);
    let last = paths.file_until(|text| !text.contains("\"gray\"")).await;
    assert_eq!(lost_lines(&after, &last), ["color = \"gray\""], "{last}");
    chief.close().await.unwrap();
    server.shutdown().await;
}

/// Files of the versions before the `0.16`: nothing is promised to them
/// (docs/v1.17/decisions.md), but none is half read, nor lost. A new server says
/// what to write and leaves the file as it was.
#[tokio::test]
async fn an_older_format_is_refused_on_a_new_server_and_stays_intact() {
    let files = files(|format| format < FORMAT);
    assert!(files.len() >= 11, "{files:?}");
    for file in files {
        let (paths, admin) = (Paths::new(), Client::new());
        let written = file.text(&admin, 0);
        paths.write(&written);
        let Err(error) = try_start(&paths, None).await else {
            panic!("{}: started", file.name);
        };
        let error = error.to_string();
        assert!(
            error.contains("config_version = 3"),
            "{}: {error}",
            file.name
        );
        assert_eq!(paths.read(), written, "{}", file.name);
    }
}

/// On a server already there, the same files are set aside whole, and a new one
/// is written from the database, with the port of the old one.
#[tokio::test]
async fn an_older_format_is_set_aside_whole_on_a_used_server() {
    for file in files(|format| format < FORMAT) {
        let (paths, admin) = (Paths::new(), Client::new());
        paths.write(&mirror_file(&admin, &channel_block(None, "gardé", "text")));
        let before = settings(&state(&paths, &admin).await);

        let port = free_port();
        let written = file.text(&admin, port);
        paths.write(&written);
        let after = settings(&state(&paths, &admin).await);
        let aside = format!("disvoice.toml.v{}", file.format());
        let aside = std::fs::read_to_string(paths.file.with_file_name(aside)).unwrap();
        assert_eq!(aside, written, "{}", file.name);
        let network = |settings: &str| settings.starts_with("network.");
        let mut before = before;
        before.retain(|at, _| !network(at));
        let lost = lost(&before, &after);
        assert!(lost.is_empty(), "{}: {lost:#?}", file.name);
        assert_eq!(after["network.websocket_port"], port.to_string());
        assert_eq!(settings(&paths.read()), after, "{}", file.name);
    }
}

fn free_port() -> u16 {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("free port");
    listener.local_addr().expect("address").port()
}

/// Names of the options in a provided file, those of its comments included:
/// `key = value`, or `key    explanation` in the description of a block.
fn named(text: &str) -> Vec<&str> {
    let is_name =
        |word: &str| !word.is_empty() && word.chars().all(|c| c.is_ascii_lowercase() || c == '_');
    let lines = text.lines().filter_map(|line| {
        let commented = line.starts_with('#');
        let line = line.trim_start_matches('#');
        let (name, rest) = line.trim_start().split_once(' ')?;
        let shown = rest.starts_with("= ");
        let explained = commented && line.starts_with("   ") && rest.starts_with(' ');
        (is_name(name) && (shown || explained)).then_some(name)
    });
    lines.collect()
}

/// F632: the provided file offers no option that the server does not read, even
/// in its comments, and misses none. `every_setting.toml` has them all:
/// `provisioning/tests/seeding.rs`.
#[test]
fn the_provided_file_and_the_server_have_the_same_options() {
    // Written by the server, or for one installation only.
    let apart = ["id", "public_audio_address"];
    let read = named(include_str!("every_setting.toml"));
    let provided = named(DEFAULT_CONFIG);
    let unread: Vec<_> = provided
        .iter()
        .filter(|name| !read.contains(name) && !apart.contains(name))
        .collect();
    assert!(unread.is_empty(), "provided, but never read: {unread:?}");
    let absent: Vec<_> = read
        .iter()
        .filter(|name| !provided.contains(name))
        .collect();
    assert!(absent.is_empty(), "read, but not provided: {absent:?}");
    for name in apart {
        assert!(provided.contains(&name), "{name}");
    }
}
