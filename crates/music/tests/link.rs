//! Connection of the program to a fake server that speaks the real protocol
//! (F545): proof of the key, requests, losses, refusals and replacement.

mod common;

use std::time::Duration;

use common::extractor::{EMPTY, LONGEST, SLOW, UNKNOWN, minute, ready, text};
use common::program::{program, quick};
use common::server::{FakeServer, Session, version};
use common::until;
use disvoice_music::link::Delays;
use disvoice_protocol::companion::{
    CompanionFailure, CompanionFault, CompanionHealth, CompanionRefusal, FromCompanion, ToCompanion,
};
use disvoice_protocol::{
    Challenge, MAX_FRAME_BYTES, OLDEST_PROTOCOL_VERSION, PROTOCOL_VERSION, PlaybackCount,
    PlaybackSearch, PlaylistId, RequestId, RetryDelay, VideoId,
};
use tokio_tungstenite::tungstenite::Message;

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
        reason: CompanionFault::YoutubeRefuses {
            retry_in_ms: RetryDelay::new(600_000).unwrap(),
        },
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
}

/// Asks for this playlist and reads every part of the answer: its videos, how
/// many each part has, and the length of the longest message.
async fn listed(
    session: &mut Session,
    playlist: &str,
    limit: u64,
) -> (Vec<String>, Vec<usize>, usize) {
    let request_id = RequestId(4);
    let list = ToCompanion::List {
        request_id,
        playlist_id: PlaylistId::new(playlist).unwrap(),
        limit: PlaybackCount::new(limit).unwrap(),
    };
    session.send(&list).await;
    let (mut all, mut sizes, mut longest) = (Vec::new(), Vec::new(), 0);
    loop {
        let message = session.receive().await;
        longest = longest.max(serde_json::to_string(&message).unwrap().len());
        let FromCompanion::Listed {
            request_id: answered,
            title: Some(title),
            videos,
            total: 480,
            last,
        } = message
        else {
            panic!("listed expected: {message:.200?}");
        };
        assert_eq!(answered, request_id);
        assert!(playlist == LONGEST || title.as_str() == playlist);
        let videos = videos.into_inner();
        sizes.push(videos.len());
        all.extend(videos.iter().map(|video| video.video_id.to_string()));
        if last {
            return (all, sizes, longest);
        }
    }
}

/// F519: a playlist comes in parts of 50 videos, in order, each with the name
/// and the length of the playlist, the last one said to be so; with the longest
/// titles, each fits in a frame.
#[tokio::test]
async fn a_playlist_comes_in_parts() {
    let server = FakeServer::start().await;
    let _program = program(&server, quick());
    let (mut session, _) = server.accepted().await;
    for (playlist, limit, parts) in [
        ("PLa", 7, &[7][..]),
        ("PLa", 50, &[50]),
        ("PLa", 51, &[50, 1]),
        (LONGEST, 200, &[50, 50, 50, 50]),
        (EMPTY, 200, &[0]),
    ] {
        let (videos, sizes, longest) = listed(&mut session, playlist, limit).await;
        assert_eq!(sizes, parts, "{playlist} {limit}");
        assert!(videos.is_sorted(), "{videos:?}");
        assert_eq!(videos.len(), sizes.iter().sum::<usize>());
        assert!(longest <= MAX_FRAME_BYTES, "{longest} bytes");
        assert!(playlist != LONGEST || longest > MAX_FRAME_BYTES / 2);
    }
    // Nothing is left behind the last part.
    session.send(&search(5)).await;
    let found = session.receive().await;
    assert!(matches!(found, FromCompanion::Found { .. }), "{found:?}");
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

/// F623: nothing is signed for a server under the minimum.
#[tokio::test]
async fn an_outdated_server_gets_no_proof() {
    let server = FakeServer::start().await;
    let _program = program(&server, quick());
    let mut session = server.connection().await;
    let hello = ToCompanion::Hello {
        protocol_version: OLDEST_PROTOCOL_VERSION - 1,
        challenge: Challenge::from_bytes([1; 32]),
    };
    session.send(&hello).await;
    assert_eq!(session.next().await, None);
    nobody(&server, Duration::from_millis(300)).await;
}

/// F623, F622: a newer server gets the proof of this version, and decides; what
/// it says that this version does not know is ignored, or answered at once if
/// it waits for an answer.
#[tokio::test]
async fn a_newer_server_is_served() {
    for version in [
        OLDEST_PROTOCOL_VERSION,
        PROTOCOL_VERSION,
        PROTOCOL_VERSION + 1,
    ] {
        let server = FakeServer::start().await;
        let _program = program(&server, quick());
        let mut session = server.connection().await;
        session.check_key_as(version).await;
        session.send(&ToCompanion::Accepted).await;
        let FromCompanion::Status(_) = session.receive().await else {
            panic!("status expected");
        };
        for (unknown, answered) in [
            (r#"{"type": "from_the_future"}"#, None),
            (r#"{"type": "from_the_future", "request_id": 1}"#, Some(1)),
        ] {
            session.send_raw(Message::text(unknown)).await;
            if let Some(number) = answered {
                let failed = FromCompanion::Failed {
                    request_id: RequestId(number),
                    reason: CompanionFailure::Internal,
                };
                assert_eq!(session.receive().await, failed);
            }
            session.send(&search(2)).await;
            let answer = session.receive().await;
            let FromCompanion::Found { request_id, .. } = answer else {
                panic!("found expected: {answer:?}");
            };
            assert_eq!(request_id, RequestId(2));
        }
    }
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
