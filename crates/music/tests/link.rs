//! Connection of the program to a fake server that speaks the real protocol
//! (F545): proof of the key, requests, losses, refusals and replacement.

mod common;

use std::sync::Arc;
use std::time::Duration;

use common::extractor::{FakeExtractor, SLOW, UNKNOWN, minute, ready, text};
use common::server::{FakeServer, Session, version};
use common::until;
use disvoice_music::CompanionKey;
use disvoice_music::link::{Delays, Link};
use disvoice_protocol::companion::{
    CompanionFailure, CompanionFault, CompanionHealth, CompanionRefusal, FromCompanion, StreamId,
    ToCompanion,
};
use disvoice_protocol::{
    Challenge, PROTOCOL_VERSION, PlaybackCount, PlaybackSearch, PlaylistId, PublicKey, RequestId,
    VideoId,
};
use tempfile::TempDir;
use tokio::task::JoinHandle;
use tokio_tungstenite::tungstenite::Message;

/// The program without `yt-dlp`, connected to a fake server; stopped with
/// the test.
struct Program {
    extractor: Arc<FakeExtractor>,
    public_key: PublicKey,
    task: JoinHandle<()>,
    _folder: TempDir,
}

impl Drop for Program {
    fn drop(&mut self) {
        self.task.abort();
    }
}

/// Short waits; the long ones never end during a test.
fn quick() -> Delays {
    Delays {
        lost: Duration::from_millis(20),
        lost_most: Duration::from_millis(50),
        refused: Duration::from_millis(1_500),
        refused_most: Duration::from_millis(1_500),
        ..Delays::default()
    }
}

fn program(server: &FakeServer, delays: Delays) -> Program {
    let folder = tempfile::tempdir().unwrap();
    let key = CompanionKey::load_or_create(folder.path()).unwrap();
    let public_key = key.public_key();
    let extractor = Arc::new(FakeExtractor::new());
    let link = Link {
        address: server.address().parse().unwrap(),
        key,
        delays,
    };
    let served = Arc::clone(&extractor);
    let task = tokio::spawn(async move {
        link.run(&served).await;
    });
    Program {
        extractor,
        public_key,
        task,
        _folder: folder,
    }
}

fn describe(number: u32, video: &str) -> ToCompanion {
    ToCompanion::Describe {
        request_id: RequestId(number),
        video_id: VideoId::new(video).unwrap(),
    }
}

/// Nobody connects during `time`.
async fn nobody(server: &FakeServer, time: Duration) {
    let connection = tokio::time::timeout(time, server.connection()).await;
    assert!(connection.is_err(), "the program came back");
}

/// The key of the program, checked with the certificate it saw.
#[tokio::test]
async fn the_program_proves_its_key_then_says_its_state() {
    let server = FakeServer::start().await;
    let program = program(&server, quick());
    let mut session = server.connection().await;
    let auth = session.check_key().await;
    assert_eq!(auth.public_key, program.public_key);
    session.send(&ToCompanion::Accepted).await;
    assert_eq!(session.receive().await, FromCompanion::Status(ready()));

    let degraded = CompanionHealth::Degraded {
        yt_dlp: Some(version("2026.12.22")),
        reason: CompanionFault::YoutubeRefuses,
    };
    program.extractor.announce(degraded.clone());
    assert_eq!(session.receive().await, FromCompanion::Status(degraded));
}

#[tokio::test]
async fn each_request_has_its_answer() {
    let server = FakeServer::start().await;
    let _program = program(&server, quick());
    let (mut session, _) = server.accepted().await;
    session.send(&describe(1, "aaaaaaaaaaa")).await;
    let described = FromCompanion::Described {
        request_id: RequestId(1),
        title: text("aaaaaaaaaaa"),
        duration_ms: minute(),
    };
    assert_eq!(session.receive().await, described);

    session.send(&describe(2, UNKNOWN)).await;
    let failed = FromCompanion::Failed {
        request_id: RequestId(2),
        reason: CompanionFailure::NotFound,
    };
    assert_eq!(session.receive().await, failed);

    session.send(&search(3)).await;
    let FromCompanion::Found {
        request_id: RequestId(3),
        results,
    } = session.receive().await
    else {
        panic!("found expected");
    };
    assert_eq!(results.as_slice()[0].title, text("a song"));

    let list = ToCompanion::List {
        request_id: RequestId(4),
        playlist_id: PlaylistId::new("PLa").unwrap(),
        limit: PlaybackCount::new(7).unwrap(),
    };
    session.send(&list).await;
    let FromCompanion::Listed {
        request_id: RequestId(4),
        videos,
        total: 80,
    } = session.receive().await
    else {
        panic!("listed expected");
    };
    assert_eq!(videos.as_slice().len(), 7);
}

fn search(number: u32) -> ToCompanion {
    ToCompanion::Search {
        request_id: RequestId(number),
        text: PlaybackSearch::new("a song").unwrap(),
    }
}

#[tokio::test]
async fn a_slow_request_does_not_hold_the_others() {
    let server = FakeServer::start().await;
    let program = program(&server, quick());
    let (mut session, _) = server.accepted().await;
    session.send(&describe(1, SLOW)).await;
    session.send(&search(2)).await;
    let first = session.receive().await;
    assert!(matches!(first, FromCompanion::Found { .. }), "{first:?}");
    program.extractor.release();
    let second = session.receive().await;
    assert!(
        matches!(second, FromCompanion::Described { .. }),
        "{second:?}"
    );
}

/// A flood is answered, without anything started.
#[tokio::test]
async fn requests_beyond_the_bound_fail_at_once() {
    let server = FakeServer::start().await;
    let program = program(&server, quick());
    let (mut session, _) = server.accepted().await;
    for number in 0..65 {
        session.send(&describe(number, SLOW)).await;
    }
    let failed = FromCompanion::Failed {
        request_id: RequestId(64),
        reason: CompanionFailure::Internal,
    };
    assert_eq!(session.receive().await, failed);
    assert_eq!(program.extractor.waiting(), 64);
}

/// The sound comes with T221: until then, the server is told at once.
#[tokio::test]
async fn a_piece_of_music_is_refused_for_now() {
    let server = FakeServer::start().await;
    let _program = program(&server, quick());
    let (mut session, _) = server.accepted().await;
    let stream = StreamId(3);
    let video_id = VideoId::new("aaaaaaaaaaa").unwrap();
    session.send(&ToCompanion::Open { stream, video_id }).await;
    let failed = FromCompanion::StreamFailed {
        stream,
        reason: CompanionFailure::Internal,
    };
    assert_eq!(session.receive().await, failed);
}

/// Server cut: the requests in progress are abandoned, and the program comes
/// back with the same key.
#[tokio::test]
async fn a_lost_server_is_found_again() {
    let server = FakeServer::start().await;
    let program = program(&server, quick());
    for _ in 0..3 {
        let (mut session, _) = server.accepted().await;
        session.send(&describe(1, SLOW)).await;
        until("request started", || program.extractor.waiting() == 1).await;
        drop(session);
        until("request abandoned", || program.extractor.waiting() == 0).await;
    }
    let mut session = server.connection().await;
    assert_eq!(session.check_key().await.public_key, program.public_key);
}

/// A connection that dies without a word (machine off, cable) is noticed.
#[tokio::test]
async fn a_silent_server_is_left() {
    let server = FakeServer::start().await;
    let delays = Delays {
        ping: Duration::from_millis(50),
        silence: Duration::from_secs(2),
        ..quick()
    };
    let _program = program(&server, delays);
    // Kept open, but never read: no pong comes back.
    let (_session, _) = server.accepted().await;
    let (mut second, _) = server.accepted().await;
    // One that answers is kept.
    second.send(&search(1)).await;
    let found = second.receive().await;
    assert!(matches!(found, FromCompanion::Found { .. }), "{found:?}");
}

/// F545: refused, at the door or later (key withdrawn), the program waits
/// longer, then tries again.
#[tokio::test]
async fn a_refused_program_waits_then_tries_again() {
    let server = FakeServer::start().await;
    let _program = program(&server, quick());
    let refused = |reason| ToCompanion::Refused { reason };
    let wait = Duration::from_millis(300);

    let mut session = server.connection().await;
    session.check_key().await;
    session.send(&refused(CompanionRefusal::UnknownKey)).await;
    assert_eq!(session.next().await, None);
    nobody(&server, wait).await;

    let mut session = server.connection().await;
    session
        .send(&refused(CompanionRefusal::TooManyAttempts))
        .await;
    assert_eq!(session.next().await, None);
    nobody(&server, wait).await;

    let (mut session, _) = server.accepted().await;
    session.send(&refused(CompanionRefusal::UnknownKey)).await;
    assert_eq!(session.next().await, None);
    nobody(&server, wait).await;
    server.accepted().await;
}

/// F545: replaced, it never comes back, so two programs with the same key do
/// not chase each other.
#[tokio::test]
async fn a_replaced_program_stays_idle() {
    let server = FakeServer::start().await;
    let program = program(&server, quick());
    let (mut session, _) = server.accepted().await;
    session.send(&describe(1, SLOW)).await;
    until("request started", || program.extractor.waiting() == 1).await;
    session.send(&ToCompanion::Replaced).await;
    assert_eq!(session.next().await, None);
    until("request abandoned", || program.extractor.waiting() == 0).await;
    nobody(&server, Duration::from_secs(1)).await;
    assert!(!program.task.is_finished());
}

/// Nothing is signed for a server of another version.
#[tokio::test]
async fn another_version_of_the_protocol_gets_no_proof() {
    let server = FakeServer::start().await;
    let _program = program(&server, quick());
    let mut session = server.connection().await;
    let hello = ToCompanion::Hello {
        protocol_version: PROTOCOL_VERSION + 1,
        challenge: Challenge::from_bytes([1; 32]),
    };
    session.send(&hello).await;
    assert_eq!(session.next().await, None);
    nobody(&server, Duration::from_millis(300)).await;
}

/// Out of the protocol: the connection is closed, and a new one opened.
#[tokio::test]
async fn unexpected_messages_close_the_connection() {
    let server = FakeServer::start().await;
    let _program = program(&server, quick());
    // Before the challenge, a request; then an acceptance without proof.
    for early in [search(1), ToCompanion::Accepted] {
        let mut session = server.connection().await;
        session.send(&early).await;
        assert_eq!(session.next().await, None);
    }
    async fn closes(mut session: Session, message: Message) {
        session.send_raw(message).await;
        assert_eq!(session.next().await, None);
    }
    let hostile = r#"{"type": "describe", "request_id": 1, "video_id": "--exec=reboot"}"#;
    for message in [
        Message::text("{"),
        Message::text(hostile),
        Message::text(r#"{"type": "accepted"}"#),
        Message::binary(vec![0; 8]),
        Message::text("x".repeat(70_000)),
    ] {
        let (session, _) = server.accepted().await;
        closes(session, message).await;
    }
    server.accepted().await;
}
