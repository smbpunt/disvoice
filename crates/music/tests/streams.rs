//! Pieces of music asked by the server (F544): opened, read by blocks in any
//! order, broken or refused, over the real protocol.

mod common;

use std::time::Duration;

use common::extractor::Step;
use common::pieces::{OTHER, VIDEO, connected, in_two, whole};
use common::program::{program, quick};
use common::server::FakeServer;
use common::{until, webm};
use disvoice_music::link::Delays;
use disvoice_protocol::companion::{CompanionFailure, FromCompanion};
use disvoice_protocol::{MAX_MUSIC_MS, RequestId};
use tokio_tungstenite::tungstenite::Message;

/// F544: block after block, then the end, said each time it is reached.
#[tokio::test]
async fn a_piece_is_read_to_its_end() {
    let (_server, program, mut session) = connected().await;
    program.extractor.sound_is(VIDEO, whole(620));
    session.open(3, VIDEO).await;
    session.opened(3).await;
    for from in (0..600).step_by(50) {
        session.ask(3, from.into(), 50).await;
        session.frames(3, from..from + 50).await;
    }
    session.ask(3, 600, 50).await;
    session.frames(3, 600..620).await;
    session.end(3, 620).await;
    // Exactly the last ones, then beyond.
    session.ask(3, 610, 10).await;
    session.frames(3, 610..620).await;
    session.end(3, 620).await;
    session.ask(3, 5_000, 50).await;
    session.end(3, 620).await;
}

/// F544: forward beyond what is downloaded, it waits; backward, everything
/// is still there, and does not wait for the rest.
#[tokio::test]
async fn jumps_go_both_ways() {
    let (_server, program, mut session) = connected().await;
    program.extractor.sound_is(VIDEO, in_two(1_000));
    session.open(1, VIDEO).await;
    session.opened(1).await;
    session.ask(1, 100, 1).await;
    session.frames(1, 100..101).await;
    session.ask(1, 930, 50).await;
    session.ask(1, 980, 10).await;
    session.ask(1, 7, 25).await;
    session.frames(1, 7..32).await;
    let early = tokio::time::timeout(Duration::from_millis(300), session.said()).await;
    assert!(early.is_err(), "{early:?}");
    program.extractor.release();
    session.frames(1, 930..980).await;
    session.frames(1, 980..990).await;
    assert_eq!(program.extractor.downloads(), 1);
}

/// The next piece is prepared while the current one plays; a slow one holds
/// nothing.
#[tokio::test]
async fn the_next_piece_is_ready_before_it_is_read() {
    let (_server, program, mut session) = connected().await;
    program.extractor.sound_is(VIDEO, in_two(200));
    program.extractor.sound_is(OTHER, whole(60));
    session.open(1, VIDEO).await;
    session.opened(1).await;
    // Beyond the first half: waits.
    session.ask(1, 150, 50).await;
    session.open(2, OTHER).await;
    session.opened(2).await;
    until("downloaded", || program.extractor.downloading() == 1).await;
    session.ask(2, 0, 50).await;
    session.frames(2, 0..50).await;
    program.extractor.release();
    session.frames(1, 150..200).await;
    session.end(1, 200).await;
}

/// F622: what a newer server adds does not touch the piece that plays, even
/// when it names it or waits for an answer: same connection, same download,
/// every frame in its place.
#[tokio::test]
async fn unknown_messages_do_not_cut_the_sound() {
    let (_server, program, mut session) = connected().await;
    program.extractor.sound_is(VIDEO, in_two(400));
    session.open(1, VIDEO).await;
    session.opened(1).await;
    session.ask(1, 0, 50).await;
    for unknown in [
        r#"{"type": "from_the_future"}"#,
        r#"{"type": "from_the_future", "stream": 1, "from": 0, "count": 50}"#,
        r#"{"type": "another", "stream": 1, "request_id": "seven"}"#,
    ] {
        session.send_raw(Message::text(unknown)).await;
    }
    session.ask(1, 50, 50).await;
    session.frames(1, 0..50).await;
    session.frames(1, 50..100).await;
    // Beyond the first half: this read waits while the request is answered.
    session.ask(1, 300, 50).await;
    let request = r#"{"type": "from_the_future", "request_id": 7, "stream": 1}"#;
    session.send_raw(Message::text(request)).await;
    let failed = FromCompanion::Failed {
        request_id: RequestId(7),
        reason: CompanionFailure::Internal,
    };
    assert_eq!(session.receive().await, failed);
    // A field added to a known message is ignored.
    let read = r#"{"type": "read", "stream": 1, "from": 100, "count": 50, "added": true}"#;
    session.send_raw(Message::text(read)).await;
    session.frames(1, 100..150).await;
    program.extractor.release();
    session.frames(1, 300..350).await;
    session.ask(1, 350, 50).await;
    session.frames(1, 350..400).await;
    session.end(1, 400).await;
    assert_eq!(program.extractor.downloads(), 1);
}

/// What is there is played, then the server is told; asked again, the piece
/// is downloaded again.
#[tokio::test]
async fn a_piece_broken_in_the_middle_is_played_up_to_there() {
    let (_server, program, mut session) = connected().await;
    let mut steps = in_two(200);
    steps.truncate(2);
    let refused = CompanionFailure::YoutubeUnavailable;
    steps.extend([Step::Wait, Step::Fail(refused)]);
    program.extractor.sound_is(VIDEO, steps);
    session.open(1, VIDEO).await;
    session.opened(1).await;
    session.ask(1, 0, 50).await;
    session.frames(1, 0..50).await;
    program.extractor.release();
    until("broken", || program.extractor.downloading() == 0).await;
    session.ask(1, 50, 25).await;
    session.frames(1, 50..75).await;
    session.ask(1, 5_000, 50).await;
    session.failed(1, refused).await;
    // Nothing more is sent for it.
    session.ask(1, 0, 50).await;
    until("removed", || program.sounds().is_empty()).await;

    program.extractor.sound_is(VIDEO, whole(200));
    session.open(2, VIDEO).await;
    session.opened(2).await;
    session.ask(2, 150, 50).await;
    session.frames(2, 150..200).await;
    session.end(2, 200).await;
}

/// F547: what is not the sound of a piece of music is refused with its
/// reason, and leaves nothing on the disk.
#[tokio::test]
async fn what_cannot_be_played_says_why() {
    let (_server, program, mut session) = connected().await;
    let file = webm::file(3);
    // Before its first frame.
    let cut = file[..webm::before_the_sound().len() + 40].to_vec();
    let empty = webm::file(0);
    let start = Step::Start(60_000);
    let steps = |bytes: Vec<u8>| vec![start.clone(), Step::Bytes(bytes)];
    for (number, (steps, reason)) in [
        (
            vec![Step::Fail(CompanionFailure::AdultsOnly)],
            CompanionFailure::AdultsOnly,
        ),
        (
            vec![Step::Start(MAX_MUSIC_MS + 1)],
            CompanionFailure::TooLong,
        ),
        (steps(empty), CompanionFailure::UnsupportedAudio),
        (
            steps(b"<html>".to_vec()),
            CompanionFailure::UnsupportedAudio,
        ),
        // Cut short, though the extractor calls it whole.
        (steps(cut), CompanionFailure::YoutubeUnavailable),
        // Out of order.
        (vec![Step::Bytes(file)], CompanionFailure::Internal),
        (vec![], CompanionFailure::Internal),
    ]
    .into_iter()
    .enumerate()
    {
        let stream = u32::try_from(number).unwrap();
        program.extractor.sound_is(VIDEO, steps);
        session.open(stream, VIDEO).await;
        session.failed(stream, reason).await;
    }
    until("removed", || program.sounds().is_empty()).await;
    session.open(100, OTHER).await;
    session.failed(100, CompanionFailure::NotFound).await;
}

/// F547: bounded pieces, and bounded reads of each.
#[tokio::test]
async fn too_many_pieces_or_reads_fail_at_once() {
    let (_server, program, mut session) = connected().await;
    program.extractor.sound_is(VIDEO, vec![Step::Wait]);
    for stream in 0..129 {
        session.open(stream, VIDEO).await;
    }
    session.failed(128, CompanionFailure::Internal).await;
    for _ in 0..129 {
        session.ask(5, 0, 50).await;
    }
    session.failed(5, CompanionFailure::Internal).await;
    // Both places are free again.
    session.open(129, OTHER).await;
    session.failed(129, CompanionFailure::NotFound).await;
}

/// Out of the protocol: a number already used.
#[tokio::test]
async fn a_stream_opened_twice_closes_the_connection() {
    let (server, program, mut session) = connected().await;
    program.extractor.sound_is(VIDEO, vec![Step::Wait]);
    session.open(1, VIDEO).await;
    session.open(1, VIDEO).await;
    assert_eq!(session.next().await, None);
    server.accepted().await;
}

/// A server that does not read any more makes nothing pile up: the blocks
/// wait in the file, and all arrive once it reads again.
#[tokio::test]
async fn a_slow_server_gets_everything() {
    let server = FakeServer::start().await;
    let delays = Delays {
        // Longer than the test.
        silence: Duration::from_secs(1_000),
        ..quick()
    };
    let program = program(&server, delays);
    let (mut session, _) = server.accepted().await;
    program.extractor.sound_is(VIDEO, whole(3_000));
    session.open(1, VIDEO).await;
    session.opened(1).await;
    for from in (0..3_000).step_by(50) {
        session.ask(1, from, 50).await;
    }
    tokio::time::sleep(Duration::from_millis(300)).await;
    for from in (0..3_000).step_by(50) {
        session.frames(1, from..from + 50).await;
    }
    session.end(1, 3_000).await;
}
