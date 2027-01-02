//! What the log of the program says when it and its server are too far apart
//! (F623): which side to update, once, whatever the number of tries.

mod common;

use std::time::Duration;

use common::logs::Logs;
use common::program::{program, quick};
use common::server::FakeServer;
use disvoice_music::link::Delays;
use disvoice_protocol::companion::{CompanionRefusal, ToCompanion};
use disvoice_protocol::{Challenge, OLDEST_PROTOCOL_VERSION, PROTOCOL_VERSION};

const SERVER: &str = "server too old for this program, update the server";
const PROGRAM: &str = "too old for the server, update this program";

/// Tries one after the other.
fn eager() -> Delays {
    Delays {
        refused: Duration::from_millis(10),
        refused_most: Duration::from_millis(10),
        ..quick()
    }
}

/// A server of this version that closes without a word.
async fn greets(server: &FakeServer, protocol_version: u32) {
    let mut session = server.connection().await;
    let hello = ToCompanion::Hello {
        protocol_version,
        challenge: Challenge::from_bytes([1; 32]),
    };
    session.send(&hello).await;
    // A server too old gets nothing: the program leaves.
    assert_eq!(session.next().await, None);
}

/// A server that reads the proof, then refuses it.
async fn refuses(server: &FakeServer, reason: CompanionRefusal) {
    let mut session = server.connection().await;
    session.check_key_as(PROTOCOL_VERSION + 1).await;
    session.send(&ToCompanion::Refused { reason }).await;
    assert_eq!(session.next().await, None);
}

/// Is each of these in the log this many times?
#[track_caller]
fn assert_said(logs: &str, expected: [(&str, usize); 2]) {
    for (text, times) in expected {
        assert_eq!(logs.matches(text).count(), times, "{text} in {logs}");
    }
}

/// F623: each side in its turn, each said once; said again after a program
/// that came in.
#[tokio::test]
async fn the_side_to_update_is_said_once() {
    let logs = Logs::start();
    let server = FakeServer::start().await;
    let _program = program(&server, eager());
    for _ in 0..4 {
        greets(&server, OLDEST_PROTOCOL_VERSION - 1).await;
    }
    // The program only comes back once its line is written.
    for _ in 0..4 {
        refuses(&server, CompanionRefusal::UnsupportedVersion).await;
    }
    let (session, _) = server.accepted().await;
    assert_said(&logs.take(), [(SERVER, 1), (PROGRAM, 1)]);
    drop(session);
    greets(&server, OLDEST_PROTOCOL_VERSION - 1).await;
    server.accepted().await;
    assert_said(&logs.take(), [(SERVER, 1), (PROGRAM, 0)]);
}

/// A key to declare is still said at each try, with the time to wait: the
/// admin is there, and looks for what is wrong.
#[tokio::test]
async fn a_key_not_declared_is_said_at_each_try() {
    let logs = Logs::start();
    let server = FakeServer::start().await;
    let _program = program(&server, eager());
    for _ in 0..3 {
        refuses(&server, CompanionRefusal::UnknownKey).await;
    }
    server.accepted().await;
    let logs = logs.take();
    assert_said(&logs, [("key not declared", 3), ("next try in", 3)]);
}
