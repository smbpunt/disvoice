//! Limits of the videos and right to turn on one's webcam, end to end
//! against a real server and its configuration file (F469, F470, F472,
//! F473, F475): the open admin menu follows the file, and a choice made in
//! the menu is written to it, the other settings as they were.

use std::path::Path;
use std::time::Duration;

use disvoice_server::{ServerOptions, start};

use super::admin::{admin_view, open_settings, redeem};
use super::{Client, WAIT};
use crate::app::intent::{AdminIntent, AdminTab, Intent, SelectIntent};
use crate::app::view::{AppView, FlatSettings, SelectView};

/// Settings of a server open to everyone.
const OPEN_DEFAULTS: &str = include_str!("../../../../../server/tests/open_defaults.toml");

const POLL: Duration = Duration::from_millis(20);

fn file() -> String {
    format!(
        "config_version = 3\nname = \"Miroir\"\nmax_users = 10\n\
         share_max_bitrate_kbps = 7300\n{OPEN_DEFAULTS}\
         [network]\nbind_address = \"127.0.0.1\"\nwebsocket_port = 0\naudio_port = 0\n\
         [[channels]]\nname = \"accueil\"\ntype = \"text\"\n\
         [[channels]]\nname = \"salon\"\ntype = \"voice\"\n"
    )
}

/// Dropdown of this name in the open menu, whichever the tab.
fn dropdown(view: &AppView, name: &str) -> Option<SelectView> {
    let admin = admin_view(view)?;
    let limits = admin
        .server
        .video_limits
        .iter()
        .flat_map(|view| &view.groups);
    let limits = limits.flat_map(|group| &group.selects);
    let open = admin.channels.settings.as_ref();
    let bitrate = open
        .and_then(FlatSettings::of)
        .and_then(|open| open.bitrate);
    let mut all = limits.cloned().chain(bitrate);
    all.find(|view| view.id.as_str().starts_with(name))
}

async fn value(client: &mut Client, name: &str, value: &str) -> SelectView {
    let shows = |view: &AppView| dropdown(view, name).is_some_and(|found| found.value == value);
    let view = client.wait(value, shows).await;
    dropdown(&view, name).expect("dropdown")
}

fn choose(client: &Client, view: &SelectView, label: &str) {
    let place = view.options.iter().position(|option| option.label == label);
    client.send(view.opening().expect("something to choose"));
    let place = place.expect("value offered");
    client.send(Intent::Select(SelectIntent::Choose(place)));
}

/// Waits until the file holds each of `lines`.
async fn file_with(file: &Path, lines: &[&str]) -> String {
    let reading = async {
        loop {
            let text = std::fs::read_to_string(file).expect("configuration file");
            if lines.iter().all(|line| text.contains(line)) {
                return text;
            }
            tokio::time::sleep(POLL).await;
        }
    };
    let read = tokio::time::timeout(WAIT, reading).await;
    read.unwrap_or_else(|_| panic!("{lines:?} expected in the file"))
}

#[tokio::test(flavor = "multi_thread")]
async fn the_menu_and_the_file_follow_each_other() {
    let dir = tempfile::tempdir().expect("temporary folder");
    let file = dir.path().join("disvoice.toml");
    std::fs::write(&file, self::file()).expect("configuration file");
    let options = ServerOptions {
        poll_interval: POLL,
        ..ServerOptions::mirrored(file.clone(), dir.path().join("data"))
    };
    let server = start(options).await.expect("server start");
    let mut alice = Client::launch().await;
    alice.add_server(&server, "alice").await;
    let token = server.admin_token().expect("first-start token");
    redeem(&mut alice, &token.to_hex()).await;
    alice.send(Intent::Admin(AdminIntent::Open));
    alice.send(Intent::Admin(AdminIntent::ShowTab(AdminTab::Server)));

    // A value of the file that the list does not offer is shown as it is,
    // and stays when another limit is chosen.
    value(&mut alice, "limit-share-bitrate", "7300 kbit/s").await;
    let count = value(&mut alice, "limit-webcams-per-channel", "8").await;
    choose(&alice, &count, "4");
    value(&mut alice, "limit-webcams-per-channel", "4").await;
    let kept = "share_max_bitrate_kbps = 7300";
    let written = file_with(&file, &["webcams_per_channel = 4", kept]).await;

    // A change of the file is shown in the open menu.
    std::fs::write(
        &file,
        written.replace(kept, "share_max_bitrate_kbps = 5100"),
    )
    .expect("file write");
    value(&mut alice, "limit-share-bitrate", "5100 kbit/s").await;
    value(&mut alice, "limit-webcams-per-channel", "4").await;

    // Bitrate of the voice channel, both ways too.
    alice.send(Intent::Admin(AdminIntent::ShowTab(AdminTab::Channels)));
    open_settings(&mut alice, "salon").await;
    let bitrate = value(&mut alice, "setting-Bitrate-", "64 kbit/s").await;
    choose(&alice, &bitrate, "96 kbit/s");
    value(&mut alice, "setting-Bitrate-", "96 kbit/s").await;
    let own = "bitrate_kbps = 96";
    let written = file_with(&file, &[own]).await;
    std::fs::write(&file, written.replace(own, "bitrate_kbps = 112")).expect("file write");
    value(&mut alice, "setting-Bitrate-", "112 kbit/s").await;

    alice.shutdown().await;
    server.shutdown().await;
}
