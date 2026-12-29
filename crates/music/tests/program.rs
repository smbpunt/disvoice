//! The whole program, as the admin starts it: its folder, its key, its logs,
//! and its end.

mod common;

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Stdio;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use common::server::{FakeServer, Said};
use common::yt_dlp::{FakeYtDlp, PROGRAM, alive, fails, plays, says};
use common::{soon, until, webm};
use disvoice_protocol::companion::{
    BlockLength, CompanionFailure, CompanionFault, CompanionHealth, FromCompanion, MusicFrameIndex,
    StreamId, ToCompanion,
};
use disvoice_protocol::{PlaybackSearch, RequestId, VideoId};
use rustix::process::{Pid, Signal, kill_process};
use serde_json::json;
use tempfile::TempDir;
use tokio::process::{Child, Command};

const VIDEO: &str = "-1B2c3D4e5F";

/// Starts the program with the most detailed logs.
fn start(server: &FakeServer, data: &Path, yt_dlp: Option<&FakeYtDlp>) -> Child {
    command(server, data, yt_dlp).spawn().unwrap()
}

fn command(server: &FakeServer, data: &Path, yt_dlp: Option<&FakeYtDlp>) -> Command {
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
    command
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

/// What is left of the wait, if this says that YouTube refuses the machine.
fn left(message: &FromCompanion) -> Option<u64> {
    let retry_in_ms = match message {
        FromCompanion::Failed {
            reason: CompanionFailure::AddressRefused { retry_in_ms },
            ..
        }
        | FromCompanion::StreamFailed {
            reason: CompanionFailure::AddressRefused { retry_in_ms },
            ..
        }
        | FromCompanion::Status(CompanionHealth::Degraded {
            reason: CompanionFault::YoutubeRefuses { retry_in_ms },
            ..
        }) => retry_in_ms,
        _ => return None,
    };
    Some(retry_in_ms.get())
}

/// F564, F546: a refused search says for how long, to who asked and to the
/// admin; nothing more is asked, even after a restart; the piece already
/// there is still read.
#[tokio::test]
async fn a_refusal_from_end_to_end() {
    let answer = json!({"id": VIDEO, "title": "x", "duration": 60, "format_id": "251"});
    let refused = fails("[youtube] a: Sign in to confirm you are not a bot");
    let searches = format!("case \"$*\" in *ytsearch*)\n{refused};;\nesac\n");
    let others = format!("{searches}{}", says(&answer));
    let fake = FakeYtDlp::new(&plays("/bin/cat \"$here/sound\"", &others));
    fake.put("sound", &webm::file(75));
    let folder = TempDir::new().unwrap();
    let server = FakeServer::start().await;
    let program = start(&server, folder.path(), Some(&fake));
    let (mut session, _) = server.accepted().await;
    let stream = StreamId(1);
    let open = |stream, video| ToCompanion::Open {
        stream,
        video_id: VideoId::new(video).unwrap(),
    };
    session.send(&open(stream, VIDEO)).await;
    let opened = session.receive().await;
    assert!(matches!(opened, FromCompanion::Opened { .. }), "{opened:?}");

    session.send(&search("a song")).await;
    let said = [session.receive().await, session.receive().await];
    for message in &said {
        let left = left(message).unwrap_or_else(|| panic!("{message:?}"));
        assert!((570_000..=600_000).contains(&left), "{left}");
    }
    let status = |message: &&FromCompanion| matches!(message, FromCompanion::Status(_));
    assert_eq!(said.iter().filter(status).count(), 1);
    let runs = fake.runs().len();
    session.send(&open(StreamId(2), "aaaaaaaaaaa")).await;
    assert!(left(&session.receive().await).is_some());
    let read = ToCompanion::Read {
        stream,
        from: MusicFrameIndex::new(0).unwrap(),
        count: BlockLength::new(50).unwrap(),
    };
    session.send(&read).await;
    assert!(matches!(session.said().await, Some(Said::Block(_))));
    let logs = stop(program).await;
    assert!(logs.contains("YouTube refuses the address"), "{logs}");

    let program = start(&server, folder.path(), Some(&fake));
    let (mut session, health) = server.accepted().await;
    let left_now = left(&FromCompanion::Status(health)).unwrap();
    assert!(left_now < 600_000, "{left_now}");
    session.send(&search("a song")).await;
    assert!(left(&session.receive().await).is_some());
    assert_eq!(fake.runs().len(), runs);
    stop(program).await;
}

/// F565 (#29): started during a wait, the program says that it dates from
/// before, with what is left of it; started after its end, it says nothing,
/// and a refusal is then not the first one.
#[tokio::test]
async fn a_wait_from_the_previous_start_is_said_as_such() {
    let fake = FakeYtDlp::new(&fails("[youtube] a: Sign in to confirm you are not a bot"));
    let folder = TempDir::new().unwrap();
    let server = FakeServer::start().await;
    let since = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    let minute = Duration::from_secs(60);
    let refused_until = |end: Duration| {
        fs::write(
            folder.path().join("youtube-refused"),
            end.as_millis().to_string(),
        )
        .unwrap();
    };
    let kept = "YouTube refused this machine before the restart: nothing asked for";
    let new = "YouTube refuses the address of this machine";

    // Half a minute to start, on a loaded machine.
    refused_until(since + 4 * minute - minute / 2);
    let program = start(&server, folder.path(), Some(&fake));
    let (mut session, _) = server.accepted().await;
    session.send(&search("a song")).await;
    assert!(left(&session.receive().await).is_some());
    let logs = stop(program).await;
    assert_eq!(
        logs.matches(&format!("{kept} 4 min more\n")).count(),
        1,
        "{logs}"
    );
    assert!(!logs.contains(new), "{logs}");
    assert_eq!(fake.runs().len(), 0);

    refused_until(since - minute);
    let program = start(&server, folder.path(), Some(&fake));
    let (mut session, _) = server.accepted().await;
    session.send(&search("a song")).await;
    assert!(left(&session.receive().await).is_some());
    let logs = stop(program).await;
    assert!(!logs.contains(kept), "{logs}");
    let line =
        format!("{new} (\"Sign in to confirm you're not a bot\"): nothing asked for 30 min\n");
    assert_eq!(logs.matches(&line).count(), 1, "{logs}");
    assert_eq!(
        logs.matches("\"Quand YouTube refuse\" in docs/MUSIC.md")
            .count(),
        1
    );
}

/// F547: the limit the image gives reaches `yt-dlp`.
#[tokio::test]
async fn the_number_of_processes_is_that_of_the_admin() {
    let noted = if cfg!(target_os = "linux") {
        "/bin/grep 'Max processes' /proc/self/limits"
    } else {
        "ulimit -u"
    };
    let answer = says(&json!({"entries": []}));
    let fake = FakeYtDlp::new(&format!("{noted} >\"$here/processes\"\n{answer}"));
    let folder = TempDir::new().unwrap();
    let server = FakeServer::start().await;
    let mut command = command(&server, folder.path(), Some(&fake));
    let program = command.env("DISVOICE_MUSIC_MAX_PROCESSES", "2000").spawn();
    let (mut session, _) = server.accepted().await;
    session.send(&search("a song")).await;
    session.receive().await;
    let processes = fake.noted("processes");
    assert!(processes.contains("2000"), "{processes}");
    stop(program.unwrap()).await;
}

/// A volume or a folder of another account: the program says whose it is, and
/// what it runs as.
#[tokio::test]
async fn a_data_folder_it_cannot_use_is_explained() {
    let folder = TempDir::new().unwrap();
    let server = FakeServer::start().await;
    fs::set_permissions(folder.path(), fs::Permissions::from_mode(0o500)).unwrap();
    let program = start(&server, folder.path(), None);
    let ended = soon("it stops", program.wait_with_output()).await.unwrap();
    assert!(!ended.status.success());
    let logs = String::from_utf8(ended.stderr).unwrap();
    let account = rustix::process::geteuid().as_raw();
    for expected in [
        format!("belongs to account {account}"),
        format!("runs as account {account}"),
        "docs/MUSIC.md".to_owned(),
    ] {
        assert!(logs.contains(&expected), "{expected} not in {logs}");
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
