//! Who is let in on the path of the music program (F545): the key declared by
//! the admin and its proof, the reasons told to the others, and what a program
//! set up wrong costs the members of its address: nothing.

mod common;
mod files_common;
mod music_common;
mod play_common;
mod raw_common;
mod youtube_common;

use std::time::Duration;

use common::Client;
use common::settings::OPEN_DEFAULTS;
use common::start;
use disvoice_client_core::{ConnectError, Connection};
use disvoice_protocol::companion::{CompanionAuth, CompanionRefusal, FromCompanion, ToCompanion};
use disvoice_protocol::{
    ErrorCode, FeatureState, OLDEST_PROTOCOL_VERSION, PROTOCOL_VERSION, Signature,
};
use disvoice_server::Config;
use files_common::Session;
use music_common::{KEY, Program, connected, declared, key, other_key, ready};
use play_common::{Bench, CHANNELS};
use raw_common::{Raw, Received};
use tokio_tungstenite::tungstenite::Message;

const UNKNOWN: CompanionRefusal = CompanionRefusal::UnknownKey;
const VERSION: CompanionRefusal = CompanionRefusal::UnsupportedVersion;
const FORGED: CompanionRefusal = CompanionRefusal::InvalidSignature;
const TOO_MANY: CompanionRefusal = CompanionRefusal::TooManyAttempts;

/// The declared key, by a program under the minimum (F623).
fn outdated(program: &Program) -> CompanionAuth {
    CompanionAuth {
        protocol_version: OLDEST_PROTOCOL_VERSION - 1,
        ..program.proof(&key())
    }
}

/// Is a program connected, as a newcomer sees it?
async fn music(bench: &Bench, nickname: &str) -> FeatureState {
    bench.member(nickname).await.server.features.music
}

/// F545: each refusal says why, and the address of the program is blocked
/// neither for its members nor for the program, once it is set up right.
#[tokio::test]
async fn a_program_set_up_wrong_is_told_why_and_blocks_nobody() {
    let bench = Bench::with_channels(&declared()).await;
    let server = bench.server.local_addr();
    for _ in 0..2 {
        let wrong_key = Program::refused(server, |p| p.proof(&other_key())).await;
        assert_eq!(wrong_key, UNKNOWN);
        assert_eq!(Program::refused(server, outdated).await, VERSION);
        let unsigned = |program: &Program| CompanionAuth {
            signature: Signature::from_bytes([1; 64]),
            ..program.proof(&key())
        };
        assert_eq!(Program::refused(server, unsigned).await, FORGED);
        // The certificate of someone in between.
        let intercepted = |program: &Program| program.proof_over(&key(), &[7; 32]);
        assert_eq!(Program::refused(server, intercepted).await, FORGED);
    }
    assert_eq!(music(&bench, "alice").await, FeatureState::Disabled);
    let _program = Program::connect(server, &key()).await;
    assert_eq!(music(&bench, "bob").await, FeatureState::Enabled);
    bench.server.shutdown().await;
}

/// F623: a program of an accepted or newer version is let in, its proof made
/// for its own version.
#[tokio::test]
async fn a_newer_program_is_let_in() {
    let bench = Bench::with_channels(&declared()).await;
    for version in [
        OLDEST_PROTOCOL_VERSION,
        PROTOCOL_VERSION,
        PROTOCOL_VERSION + 1,
    ] {
        let mut program = Program::open(bench.server.local_addr()).await;
        let proof = program.proof_of(&key(), version);
        program.send(&FromCompanion::Auth(proof)).await;
        assert_eq!(program.next().await, ToCompanion::Accepted, "{version}");
    }
    bench.server.shutdown().await;
}

/// F622, F623: in front of this server, a newer program can add fields, which
/// are ignored; a value that this version does not know ends the connection,
/// which is why a program never sends one to an older server.
#[tokio::test]
async fn a_newer_program_adds_fields_but_no_values() {
    let bench = Bench::with_channels(&declared()).await;
    let mut program = Program::open(bench.server.local_addr()).await;
    let auth = FromCompanion::Auth(program.proof_of(&key(), PROTOCOL_VERSION + 1));
    let newer = |message: &FromCompanion| {
        let mut message = serde_json::to_value(message).unwrap();
        message["from_the_future"] = serde_json::json!({"kind": "anything"});
        Message::text(message.to_string())
    };
    program.send_raw(newer(&auth)).await;
    assert_eq!(program.next().await, ToCompanion::Accepted);
    program
        .send_raw(newer(&FromCompanion::Status(ready())))
        .await;
    program.alive().await;
    assert_eq!(music(&bench, "alice").await, FeatureState::Enabled);

    let unknown = r#"{"type":"status","state":"degraded","yt_dlp":null,
                      "reason":{"kind":"from_the_future"}}"#;
    program.send_raw(Message::text(unknown)).await;
    program.closed().await;
    bench.server.shutdown().await;
}

/// F545: without a declared key, no key is the right one.
#[tokio::test]
async fn nobody_is_let_in_without_a_declared_key() {
    let bench = Bench::with_channels(CHANNELS).await;
    let server = bench.server.local_addr();
    let refused = Program::refused(server, |program| program.proof(&key())).await;
    assert_eq!(refused, UNKNOWN);
    bench.server.shutdown().await;
}

/// F545: ten attempts a minute, right ones included; beyond, the program is
/// told to wait, and the members of its address still come in.
#[tokio::test]
async fn attempts_are_counted_apart_from_those_of_the_members() {
    let bench = Bench::with_channels(&declared()).await;
    let server = bench.server.local_addr();
    // One of another version leaves without a word: nothing to count.
    for _ in 0..15 {
        drop(Program::open(server).await);
    }
    for _ in 0..9 {
        let refused = Program::refused(server, |program| program.proof(&other_key())).await;
        assert_eq!(refused, UNKNOWN);
    }
    drop(Program::connect(server, &key()).await);
    let refused = Program::refused(server, |program| program.proof(&key())).await;
    assert_eq!(refused, TOO_MANY);
    bench.member("alice").await;
    bench.clock.advance_seconds(61);
    drop(Program::connect(server, &key()).await);
    bench.server.shutdown().await;
}

/// The other way round: a client blocked for its failures does not cut the
/// program of its address off.
#[tokio::test]
async fn a_blocked_client_does_not_block_the_program() {
    let bench = Bench::with_channels(&declared()).await;
    let server = bench.server.local_addr();
    for _ in 0..5 {
        let mut raw = Raw::open(server).await;
        raw.send_raw(Message::text("{")).await;
        while let Received::Message(_) = raw.receive().await {}
    }
    let blocked = Client::new().connect(server, "alice", None).await;
    let blocked = refusal(blocked);
    let expected = matches!(blocked, ErrorCode::TooManyAttempts { .. });
    assert!(expected, "{blocked:?}");
    let _program = Program::connect(server, &key()).await;
    bench.server.shutdown().await;
}

/// F547: what is no `auth`, or no state, ends the connection; so does
/// silence, at each step.
#[tokio::test]
async fn a_program_that_does_not_introduce_itself_is_let_go() {
    let mut bench = Bench::with_channels(&declared()).await;
    let server = bench.server.local_addr();
    for first in [
        Message::text("{"),
        Message::text(serde_json::to_string(&FromCompanion::Status(ready())).unwrap()),
        Message::binary(vec![0; 40]),
        // Over the largest frame.
        Message::text("a".repeat(65 * 1024)),
    ] {
        let mut program = Program::open(server).await;
        program.send_raw(first).await;
        program.closed().await;
    }
    let mut silent = Program::open(server).await;
    // A sign of life is no introduction.
    silent.alive().await;
    bench.advance(10).await;
    silent.closed().await;

    let mut half = Program::open(server).await;
    let proof = half.proof(&key());
    half.send(&FromCompanion::Auth(proof)).await;
    assert_eq!(half.next().await, ToCompanion::Accepted);
    half.alive().await;
    let music = music(&bench, "alice").await;
    assert_eq!(music, FeatureState::Disabled, "no state yet");
    bench.advance(10).await;
    half.closed().await;
    bench.server.shutdown().await;
}

/// F545: it is no member: it is in no list and takes no place, on a server
/// for two people.
#[tokio::test]
async fn the_program_is_no_member() {
    let data = tempfile::tempdir().unwrap();
    let text = format!(
        "name = \"Serveur de test\"\nmax_users = 2\n{CHANNELS}\
         [playback]\ncompanion_key = \"{KEY}\"\n\
         [network]\nbind_address = \"127.0.0.1\"\nwebsocket_port = 0\naudio_port = 0\n{OPEN_DEFAULTS}"
    );
    let config = Config::from_toml(&text).unwrap();
    let server = start(common::options(config, data.path())).await.unwrap();
    let address = server.local_addr();
    let _program = Program::connect(address, &key()).await;
    let alice = Session::open(address, &Client::new(), "alice").await;
    let bob = Session::open(address, &Client::new(), "bob").await;
    assert_eq!(alice.server.users.len(), 1);
    assert_eq!(bob.server.users.len(), 2);
    assert_eq!(bob.server.features.music, FeatureState::Enabled);
    let full = Client::new().connect(address, "carol", None).await;
    assert_eq!(refusal(full), ErrorCode::ServerFull);
    server.shutdown().await;
}

/// The refusal of a client.
fn refusal(refused: Result<Connection, ConnectError>) -> ErrorCode {
    match refused {
        Err(ConnectError::Rejected(error)) => error,
        Err(other) => panic!("refusal expected: {other}"),
        Ok(_) => panic!("let in"),
    }
}

/// A server that stops does not wait for its program, silent or not.
#[tokio::test]
async fn the_server_stops_with_a_program_connected() {
    let (bench, mut program) = connected().await;
    let stopped = tokio::time::timeout(Duration::from_secs(10), bench.server.shutdown()).await;
    assert!(stopped.is_ok());
    program.closed().await;
}
