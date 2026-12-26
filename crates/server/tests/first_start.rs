//! First start on a new database with a configuration file already filled
//! (F475): every setting of the file applies and stays, those of the
//! previous versions included. That the file used here leaves none out:
//! `provisioning/tests/seeding.rs`.

mod common;
mod mirror_common;
mod support;

use common::Client;
use disvoice_client_core::Connection;
use disvoice_protocol::{
    ChannelKind, FeatureState, PlaybackPolicy, PriorityAttenuation, ServerSnapshot,
};
use disvoice_server::RunningServer;
use mirror_common::{Paths, SETTLE, start_mirrored, try_start};

/// Every setting of the file, each with another value than its default.
const EVERY_SETTING: &str = include_str!("every_setting.toml");

/// Lines of `text` that say something, without the identifiers given by the
/// server.
fn said(text: &str) -> Vec<&str> {
    let lines = text.lines().map(str::trim);
    lines
        .filter(|line| !line.is_empty() && !line.starts_with('#') && !line.starts_with("id = "))
        .collect()
}

/// A few values that `welcome` gives, old and new.
fn assert_applied(state: &ServerSnapshot) {
    assert_eq!(state.name.as_str(), "Tout changé");
    assert_eq!(state.default_bitrate.kbps(), 96);
    let limits = state.video_limits;
    assert_eq!(limits.share_bitrate.kbps(), 6000);
    assert_eq!(limits.share_frame_rate.fps(), 30);
    assert_eq!(limits.webcams_per_channel.get(), 3);
    assert_eq!(limits.webcam_bitrate.get(), 900);
    let attenuation = PriorityAttenuation::from_percent(20).unwrap();
    assert_eq!(state.priority_attenuation_percent, attenuation);
    assert_eq!(state.features.playback, FeatureState::Disabled);
    let rights = state.channels.iter().map(|channel| match channel.kind {
        ChannelKind::Voice { playback, .. } => Some(playback),
        ChannelKind::Text => None,
    });
    let expected = [PlaybackPolicy::Admins, PlaybackPolicy::Nobody].map(Some);
    assert_eq!(rights.collect::<Vec<_>>(), expected);
}

async fn connected(admin: &Client, server: &RunningServer) -> Connection {
    let address = server.local_addr();
    let connection = admin.connect(address, "chef", None).await.unwrap();
    assert_applied(&connection.welcome().server);
    connection
}

/// F475: the settings of the file are those of the server from the first
/// start, are not written over by those of a new database, and are still
/// there after a restart.
#[tokio::test]
async fn every_setting_of_the_file_applies_and_stays() {
    let admin = Client::new();
    let key = admin.identity.public_key().to_hex();
    let text = EVERY_SETTING.replace(&"a".repeat(64), &key);
    let paths = Paths::new();
    paths.write(&text);
    for start in ["first", "second"] {
        let server = start_mirrored(&paths).await;
        let mut chief = connected(&admin, &server).await;
        // State of the server, written out in full.
        let state = chief.get_config().await.unwrap().toml;
        let state = said(state.as_str());
        for line in said(&text) {
            assert!(state.contains(&line), "{start} start, {line}:\n{state:#?}");
        }
        tokio::time::sleep(SETTLE).await;
        assert_eq!(said(&paths.read()), said(&text), "{start} start");
        server.shutdown().await;
    }
}

/// F475: a file refused at the first start says which line, and leaves the
/// database new: once corrected, all of it applies.
#[tokio::test]
async fn a_refused_file_says_its_line_and_starts_once_corrected() {
    let admin = Client::new();
    let key = admin.identity.public_key().to_hex();
    let text = EVERY_SETTING.replace(&"a".repeat(64), &key);
    let paths = Paths::new();
    let invalid = text.replace("webcams_per_channel = 3", "webcams_per_channel = 17");
    let number = 1 + invalid
        .lines()
        .position(|line| line.ends_with("= 17"))
        .unwrap();
    paths.write(&invalid);
    let Err(error) = try_start(&paths, None).await else {
        panic!("started on an invalid file");
    };
    let error = error.to_string();
    assert!(error.contains(&format!("ligne {number}")), "{error}");
    assert!(error.contains("« webcams_per_channel »"), "{error}");
    assert_eq!(paths.read(), invalid);

    paths.write(&text);
    let server = start_mirrored(&paths).await;
    connected(&admin, &server).await;
    server.shutdown().await;
}
