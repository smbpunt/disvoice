//! The music program that comes, changes and goes (F545, F546): what the
//! admins and the others are told, the key withdrawn live, and another program
//! that takes its place.

mod common;
mod files_common;
mod mirror_common;
mod music_common;
mod play_common;
mod playback_common;
mod raw_common;
mod support;
mod youtube_common;

use common::Client;
use disvoice_protocol::companion::{
    CompanionFault, CompanionHealth, CompanionRefusal, FromCompanion, ToCompanion,
};
use disvoice_protocol::{
    CompanionState, DirectEvent, FeatureState, PlaybackFailure, PublicKey, RetryDelay,
    ServerMessage,
};
use files_common::Session;
use mirror_common::{Paths, mirror_file, start_mirrored};
use music_common::{
    KEY, Program, accepted, connected, declared, found, key, other_key, pass, ready, results,
    search, version,
};
use play_common::Bench;
use playback_common::{OFF, ON, heard, next_status, status, status_of, switch};

/// The program of the tests, in good health.
fn working() -> CompanionState {
    CompanionState::Ready {
        version: version("0.14.0"),
        yt_dlp: version("2026.12.22"),
    }
}

/// State of the music that this `server_features_changed` tells.
fn music_of(message: &ServerMessage) -> Option<FeatureState> {
    match message {
        ServerMessage::Direct(DirectEvent::ServerFeaturesChanged { features }) => {
            Some(features.music)
        }
        _ => None,
    }
}

/// States of the music, and `playback_status`, among these messages.
fn told(messages: &[ServerMessage]) -> (Vec<FeatureState>, usize) {
    let music = messages.iter().filter_map(music_of).collect();
    (music, messages.iter().filter_map(status_of).count())
}

/// The `[playback]` section of this file: others have a switch too.
fn playback(text: &str) -> &str {
    let (_, section) = text.split_once("[playback]\n").unwrap();
    section.split("\n[").next().unwrap()
}

/// F546: everyone learns that music becomes possible, then no longer; only
/// the admins learn why, and each state of the program once.
#[tokio::test]
async fn its_state_goes_to_the_admins_and_its_presence_to_everyone() {
    let mut bench = Bench::with_channels(&declared()).await;
    let server = bench.server.local_addr();
    let mut alice = bench.member("alice").await;
    assert_eq!(alice.server.features.music, OFF);
    let mut program = Program::connect(server, &key()).await;
    assert_eq!(next_status(&mut bench.root).await, (ON, working()));

    let retry_in_ms = RetryDelay::new(600_000).unwrap();
    let reason = CompanionFault::YoutubeRefuses { retry_in_ms };
    let ill = CompanionHealth::Degraded {
        yt_dlp: Some(version("2026.12.22")),
        reason,
    };
    let degraded = CompanionState::Degraded {
        version: version("0.14.0"),
        yt_dlp: Some(version("2026.12.22")),
        reason,
    };
    // Said twice, told once.
    for health in [ready(), ill.clone(), ill, ready()] {
        program.send(&FromCompanion::Status(health)).await;
    }
    assert_eq!(next_status(&mut bench.root).await, (ON, degraded));
    assert_eq!(next_status(&mut bench.root).await, (ON, working()));
    let to_alice = heard(&mut alice, server, "un").await;
    assert_eq!(told(&to_alice), (vec![ON], 0), "{to_alice:?}");

    // Switched off, music is no longer possible, program or not; the program
    // stays.
    switch(&mut bench.root, OFF).await.unwrap();
    program.alive().await;
    assert_eq!(status(&mut bench.root).await, Ok((OFF, working())));
    switch(&mut bench.root, ON).await.unwrap();
    drop(program);
    let absent = (ON, CompanionState::Absent);
    bench
        .root
        .wait_for(|m| status_of(m).as_ref() == Some(&absent))
        .await;
    let to_alice = heard(&mut alice, server, "deux").await;
    assert_eq!(told(&to_alice), (vec![OFF, ON, OFF], 0), "{to_alice:?}");
    bench.server.shutdown().await;
}

/// F545: the line of the key changed then removed in the file: the program is
/// told and disconnected at once, and everyone knows; it does not come back
/// with a key that is no longer declared.
#[tokio::test]
async fn a_key_withdrawn_live_disconnects_the_program() {
    let admin = Client::new();
    let paths = Paths::new();
    let line = format!("companion_key = \"{KEY}\"\n");
    let text = mirror_file(&admin, &format!("[playback]\n{line}"));
    paths.write(&text);
    let server = start_mirrored(&paths).await;
    let address = server.local_addr();
    let mut root = Session::open(address, &admin, "root").await;
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let mut program = Program::connect(address, &key()).await;
    assert_eq!(next_status(&mut root).await, (ON, working()));

    let next = PublicKey::from_bytes(other_key().verifying_key().to_bytes());
    let mut file = paths.read().replace(KEY, &next.to_hex());
    paths.write(&file);
    assert_eq!(program.refusal().await, CompanionRefusal::UnknownKey);
    assert_eq!(next_status(&mut root).await, (ON, CompanionState::Absent));
    let refused = Program::refused(address, |program| program.proof(&key())).await;
    assert_eq!(refused, CompanionRefusal::UnknownKey);

    let mut program = Program::connect(address, &other_key()).await;
    assert_eq!(next_status(&mut root).await, (ON, working()));
    // What changes nothing about the key leaves it there. The file follows each
    // time: once it has, the server has nothing left to write there.
    for (state, line) in [(OFF, "enabled = false"), (ON, "enabled = true")] {
        switch(&mut root, state).await.unwrap();
        file = paths.file_until(|text| playback(text).contains(line)).await;
    }
    program.alive().await;
    let declared = format!("companion_key = \"{}\"\n", next.to_hex());
    paths.write(&file.replace(&declared, ""));
    assert_eq!(program.refusal().await, CompanionRefusal::UnknownKey);
    let none = (ON, CompanionState::NotConfigured);
    root.wait_for(|m| status_of(m).as_ref() == Some(&none))
        .await;
    let to_alice = heard(&mut alice, address, "bob").await;
    let music = told(&to_alice);
    assert_eq!(music, (vec![ON, OFF, ON, OFF, ON, OFF], 0), "{to_alice:?}");
    server.shutdown().await;
}

/// F545: a second program with the same key takes the place of the first,
/// which is told, and whose requests end; nobody else notices.
#[tokio::test]
async fn another_program_with_the_key_takes_its_place() {
    let (mut bench, mut first) = connected().await;
    let server = bench.server.local_addr();
    let mut alice = bench.member("alice").await;
    let id = accepted(&mut alice, search("une chanson")).await;
    first.asked_search().await;

    let mut second = Program::connect(server, &key()).await;
    assert_eq!(first.next().await, ToCompanion::Replaced);
    first.closed().await;
    let lost = results(&mut alice, id).await;
    assert_eq!(lost, Err(PlaybackFailure::MusicUnavailable));
    let id = accepted(&mut alice, search("une chanson")).await;
    second
        .find(vec![found("aaaaaaaaaaa", "Une chanson", 60)])
        .await;
    assert_eq!(results(&mut alice, id).await.unwrap().len(), 1);
    assert_eq!(status(&mut bench.root).await, Ok((ON, working())));
    let to_alice = heard(&mut alice, server, "bob").await;
    assert_eq!(told(&to_alice), (vec![], 0), "{to_alice:?}");
    bench.server.shutdown().await;
}

/// F545: thirty seconds without a sign of life: it is no longer there.
#[tokio::test]
async fn a_silent_program_is_lost() {
    let (mut bench, mut program) = connected().await;
    assert_eq!(next_status(&mut bench.root).await, (ON, working()));
    pass(&mut bench, &mut program, 60).await;
    assert_eq!(status(&mut bench.root).await, Ok((ON, working())));
    bench.advance(30).await;
    let absent = (ON, CompanionState::Absent);
    assert_eq!(next_status(&mut bench.root).await, absent);
    program.closed().await;
    bench.server.shutdown().await;
}
