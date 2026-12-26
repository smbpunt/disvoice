//! What is kept of the sounds, and for how long (F551), seen from the server
//! and from the disk.

mod common;

use std::os::unix::fs::PermissionsExt;
use std::time::Duration;

use common::extractor::{Step, ready};
use common::pieces::{OTHER, VIDEO, connected, connected_with, in_two, opened, whole};
use common::{until, webm};
use disvoice_music::sounds::SoundLimits;
use disvoice_protocol::companion::{
    CompanionFailure, CompanionFault, CompanionHealth, FromCompanion, StreamId,
};

/// F551: the same video in several channels is downloaded once, and kept a
/// while: played again, it is there.
#[tokio::test]
async fn a_sound_is_downloaded_once() {
    let (_server, program, mut session) = connected().await;
    program.extractor.sound_is(VIDEO, whole(60));
    for stream in [1, 2] {
        session.open(stream, VIDEO).await;
        session.opened(stream).await;
    }
    session.close(1).await;
    session.close(2).await;
    session.open(4, VIDEO).await;
    session.opened(4).await;
    session.ask(4, 0, 2).await;
    session.frames(4, 0..2).await;
    assert_eq!(program.extractor.downloads(), 1);

    let files = program.sounds();
    assert_eq!(files.len(), 1);
    let mode = files[0].0.metadata().unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
    let name = files[0].0.file_name().unwrap().to_str().unwrap();
    assert_eq!(name, "-1B2c3D4e5F.0");
}

/// F551: nobody wants it any more, the download stops and leaves nothing.
#[tokio::test]
async fn a_closed_piece_stops_its_download() {
    let (_server, program, mut session) = connected().await;
    program.extractor.sound_is(VIDEO, in_two(200));
    for stream in [1, 2] {
        session.open(stream, VIDEO).await;
        session.opened(stream).await;
    }
    session.ask(1, 190, 10).await;
    session.close(1).await;
    // The second one still wants it.
    session.ask(2, 0, 10).await;
    session.frames(2, 0..10).await;
    assert_eq!(program.extractor.downloading(), 1);
    session.close(2).await;
    until("stopped", || program.extractor.downloading() == 0).await;
    until("removed", || program.sounds().is_empty()).await;
    // Reads of a closed piece are ignored.
    session.ask(2, 0, 10).await;
    program.extractor.sound_is(OTHER, whole(10));
    session.open(3, OTHER).await;
    session.opened(3).await;
}

/// F551: removed a while after the last reader, not before.
#[tokio::test]
async fn a_sound_is_removed_after_its_time() {
    let limits = SoundLimits {
        keep: Duration::from_millis(200),
        ..SoundLimits::default()
    };
    let (_server, program, mut session) = connected_with(limits).await;
    program.extractor.sound_is(VIDEO, whole(60));
    session.open(1, VIDEO).await;
    session.opened(1).await;
    tokio::time::sleep(Duration::from_millis(600)).await;
    assert_eq!(program.sounds().len(), 1);
    session.close(1).await;
    until("removed", || program.sounds().is_empty()).await;
}

/// F549: the server is back within the minute, for the same place of a piece
/// that was still coming.
#[tokio::test]
async fn a_lost_connection_does_not_lose_the_sound() {
    let (server, program, mut session) = connected().await;
    program.extractor.sound_is(VIDEO, in_two(200));
    session.open(1, VIDEO).await;
    session.opened(1).await;
    drop(session);
    let (mut session, _) = server.accepted().await;
    program.extractor.release();
    session.open(1, VIDEO).await;
    session.opened(1).await;
    session.ask(1, 170, 30).await;
    session.frames(1, 170..200).await;
    session.end(1, 200).await;
    assert_eq!(program.extractor.downloads(), 1);
}

/// F551: the server never comes back, the download stops.
#[tokio::test]
async fn a_download_without_a_server_stops() {
    let limits = SoundLimits {
        linger: Duration::from_millis(100),
        ..SoundLimits::default()
    };
    let (_server, program, mut session) = connected_with(limits).await;
    program.extractor.sound_is(VIDEO, in_two(200));
    session.open(1, VIDEO).await;
    session.opened(1).await;
    drop(session);
    until("stopped", || program.extractor.downloading() == 0).await;
    until("removed", || program.sounds().is_empty()).await;
}

/// F546, F551: no room, even without the sounds nobody uses: the piece
/// fails and the admin is told, until one fits. What is being read stays.
#[tokio::test]
async fn a_full_cache_is_said_and_never_takes_what_is_read() {
    let size = |frames| (0..frames).map(|n| webm::frame(n).len() as u64 + 2).sum();
    let limits = SoundLimits {
        total_bytes: size(300),
        ..SoundLimits::default()
    };
    let (_server, program, mut session) = connected_with(limits).await;
    program.extractor.sound_is(VIDEO, whole(200));
    program.extractor.sound_is(OTHER, whole(150));
    session.open(1, VIDEO).await;
    session.opened(1).await;
    session.open(2, OTHER).await;
    let failed = FromCompanion::StreamFailed {
        stream: StreamId(2),
        reason: CompanionFailure::Internal,
    };
    let CompanionHealth::Ready { yt_dlp } = ready() else {
        panic!("ready expected");
    };
    let full = CompanionHealth::Degraded {
        yt_dlp: Some(yt_dlp),
        reason: CompanionFault::DiskFull,
    };
    session.both(failed, FromCompanion::Status(full)).await;
    session.ask(1, 150, 50).await;
    session.frames(1, 150..200).await;
    session.end(1, 200).await;

    // Closed, the first one makes room.
    session.close(1).await;
    session.open(3, OTHER).await;
    session
        .both(opened(3), FromCompanion::Status(ready()))
        .await;
    session.ask(3, 149, 1).await;
    session.frames(3, 149..150).await;
    session.end(3, 150).await;
    let files = program.sounds();
    assert_eq!(files.len(), 1, "{files:?}");
    assert!(files[0].1 <= limits.total_bytes);
}

/// A download that never ends is cut.
#[tokio::test]
async fn a_piece_too_heavy_is_stopped() {
    let limits = SoundLimits {
        piece_bytes: 100_000,
        ..SoundLimits::default()
    };
    let (_server, program, mut session) = connected_with(limits).await;
    // Nothing in it is a frame: nothing is written, and it stops all the same.
    let mut steps = vec![
        Step::Start(60_000),
        Step::Bytes(webm::file_header()),
        Step::Bytes(webm::open(webm::SEGMENT, &webm::opus_tracks())),
    ];
    let filler = webm::element(webm::VOID, &[0; 1_000]);
    steps.extend(vec![Step::Bytes(filler); 200]);
    program.extractor.sound_is(VIDEO, steps);
    session.open(1, VIDEO).await;
    session.failed(1, CompanionFailure::TooLong).await;
}
