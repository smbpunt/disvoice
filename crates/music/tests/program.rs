//! The whole program, as the admin starts it: its folder, its key, its logs,
//! and its end.

mod common;

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Stdio;

use common::server::{FakeServer, Said};
use common::yt_dlp::{FakeYtDlp, PROGRAM, alive, plays, says};
use common::{soon, until, webm};
use disvoice_protocol::companion::{
    BlockLength, CompanionFault, CompanionHealth, FromCompanion, MusicFrameIndex, StreamId,
    ToCompanion,
};
use disvoice_protocol::{PlaybackSearch, RequestId, VideoId};
use rustix::process::{Pid, Signal, kill_process};
use serde_json::json;
use tempfile::TempDir;
use tokio::process::{Child, Command};

const VIDEO: &str = "-1B2c3D4e5F";

/// Starts the program with the most detailed logs.
fn start(server: &FakeServer, data: &Path, yt_dlp: Option<&FakeYtDlp>) -> Child {
    let mut command = Command::new(PROGRAM);
    command
        .env("DISVOICE_MUSIC_SERVER", server.address())
        .env("DISVOICE_MUSIC_DATA_DIR", data)
        .env("RUST_LOG", "trace,tungstenite::protocol=trace")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    // Always given: without it, the program would download the real one. No
    // test contacts Internet.
    let executable = yt_dlp.map_or_else(|| data.join("none"), FakeYtDlp::executable);
    command.env("DISVOICE_MUSIC_YT_DLP", executable);
    command.spawn().unwrap()
}

/// Stops the program like Docker does; everything it wrote.
async fn stop(program: Child) -> String {
    let pid = Pid::from_raw(program.id().unwrap().try_into().unwrap()).unwrap();
    kill_process(pid, Signal::TERM).unwrap();
    let output = soon("the program ends", program.wait_with_output())
        .await
        .unwrap();
    assert!(output.status.success());
    String::from_utf8([output.stdout, output.stderr].concat()).unwrap()
}

fn search(text: &str) -> ToCompanion {
    ToCompanion::Search {
        request_id: RequestId(1),
        text: PlaybackSearch::new(text).unwrap(),
    }
}

/// F545, F547: from the request of the server to `yt-dlp` and back; the logs
/// have the public key, and neither the secret one, nor the search, nor the
/// link that `yt-dlp` complained about.
#[tokio::test]
async fn a_search_from_end_to_end_leaves_nothing_in_the_logs() {
    let entry = json!({"id": "aaaaaaaaaaa", "title": "A song", "duration": 60});
    let fake = FakeYtDlp::new(&format!(
        "echo 'WARNING: https://192.0.2.7/?sig=secretlink' >&2\n{}",
        says(&json!({"entries": [entry]}))
    ));
    let folder = TempDir::new().unwrap();
    let data = folder.path().join("data");
    let server = FakeServer::start().await;
    let program = start(&server, &data, Some(&fake));
    let mut session = server.connection().await;
    let public_key = session.check_key().await.public_key.to_hex();
    session.send(&ToCompanion::Accepted).await;
    let status = session.receive().await;
    assert!(
        matches!(status, FromCompanion::Status(CompanionHealth::Ready { .. })),
        "{status:?}"
    );
    session.send(&search("private words")).await;
    let FromCompanion::Found { results, .. } = session.receive().await else {
        panic!("found expected");
    };
    assert_eq!(results.as_slice()[0].title.as_str(), "A song");

    let logs = stop(program).await;
    assert!(logs.contains(&format!("companion_key = \"{public_key}\"")));
    let secret = fs::read_to_string(data.join("music.key")).unwrap();
    for hidden in [secret.trim(), "private words", "secretlink", "192.0.2.7"] {
        assert!(!logs.contains(hidden), "{hidden} in {logs}");
    }
    let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(&data), 0o700);
    assert_eq!(mode(&data.join("work")), 0o700);
}

/// F544, F547: a piece of music from end to end. The logs have neither its
/// title, nor its video, nor the signed link, nor an address; the file of
/// the sound is private, and one left by a killed program is removed.
#[tokio::test]
async fn a_piece_of_music_from_end_to_end() {
    let answer = json!({"id": VIDEO, "title": "Private title", "duration": 60,
        "format_id": "251", "formats": [{"url": "https://192.0.2.7/?sig=secretlink"}]});
    let refused = "echo 'ERROR: https://192.0.2.7/?sig=secretlink: HTTP Error 403' >&2; exit 1";
    let sound = format!("[ $try = 1 ] && {{ {refused}; }}\n/bin/cat \"$here/sound\"");
    let fake = FakeYtDlp::new(&plays(&sound, &says(&answer)));
    fake.put("sound", &webm::file(75));
    let folder = TempDir::new().unwrap();
    let sounds = folder.path().join("sounds");
    fs::create_dir(&sounds).unwrap();
    fs::write(sounds.join(format!("{VIDEO}.0")), "cut short").unwrap();
    let server = FakeServer::start().await;
    let program = start(&server, folder.path(), Some(&fake));
    let (mut session, _) = server.accepted().await;

    let stream = StreamId(1);
    let video_id = VideoId::new(VIDEO).unwrap();
    session.send(&ToCompanion::Open { stream, video_id }).await;
    let opened = session.receive().await;
    let FromCompanion::Opened { duration_ms, .. } = opened else {
        panic!("opened expected: {opened:?}");
    };
    assert_eq!(duration_ms.get(), 60_000);
    let read = ToCompanion::Read {
        stream,
        from: MusicFrameIndex::new(40).unwrap(),
        count: BlockLength::new(50).unwrap(),
    };
    session.send(&read).await;
    let Some(Said::Block(block)) = session.said().await else {
        panic!("block expected");
    };
    let numbers = block.frames().iter().map(|f| webm::number(f.as_bytes()));
    assert_eq!(numbers.collect::<Vec<_>>(), (40..75).collect::<Vec<_>>());
    let end = session.receive().await;
    assert!(matches!(end, FromCompanion::End { .. }), "{end:?}");
    let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(&sounds), 0o700);
    assert_eq!(mode(&sounds.join(format!("{VIDEO}.0"))), 0o600);

    let logs = stop(program).await;
    assert!(logs.contains("LinkRefused"), "{logs}");
    for hidden in ["Private title", "secretlink", "192.0.2.7", VIDEO] {
        assert!(!logs.contains(hidden), "{hidden} in {logs}");
    }
}

/// F545, F546: the same key after a restart, the leftovers of a killed
/// program removed, and a program without `yt-dlp` that says so.
#[tokio::test]
async fn a_restart_keeps_the_key_and_empties_the_work_folder() {
    let folder = TempDir::new().unwrap();
    let server = FakeServer::start().await;
    let program = start(&server, folder.path(), None);
    let first = server.connection().await.check_key().await.public_key;
    stop(program).await;
    let work = folder.path().join("work");
    fs::create_dir(work.join("run-1")).unwrap();
    fs::write(work.join("run-1/left"), "x").unwrap();

    let program = start(&server, folder.path(), None);
    let mut session = server.connection().await;
    assert_eq!(session.check_key().await.public_key, first);
    session.send(&ToCompanion::Accepted).await;
    let missing = CompanionHealth::Degraded {
        yt_dlp: None,
        reason: CompanionFault::ExtractorMissing,
    };
    assert_eq!(session.receive().await, FromCompanion::Status(missing));
    assert_eq!(fs::read_dir(&work).unwrap().count(), 0);
    stop(program).await;
}

/// Stopped in the middle of a request, the program leaves nothing running.
#[tokio::test]
async fn a_stopped_program_takes_yt_dlp_with_it() {
    let fake = FakeYtDlp::new("/bin/sleep 1000 &\nprintf '%s\\n' $$ $! >\"$here/pids\"\nwait\n");
    let folder = TempDir::new().unwrap();
    let server = FakeServer::start().await;
    let program = start(&server, folder.path(), Some(&fake));
    let (mut session, _) = server.accepted().await;
    session.send(&search("a song")).await;
    until("started", || fake.pids().len() == 2).await;
    stop(program).await;
    let pids = fake.pids();
    until("killed", || !pids.iter().any(|pid| alive(*pid))).await;
}
