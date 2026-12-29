//! Real processes on a fake `yt-dlp` (F547): what it receives, and what
//! happens when it is slow, stuck, talkative or hostile.

mod common;

use std::path::Path;
use std::time::{Duration, Instant};

use common::yt_dlp::{FakeYtDlp, alive, describes, fails, says};
use common::{soon, until};
use disvoice_music::ytdlp::{InstallError, RunLimits, YtDlp};
use disvoice_music::{Engine, Extractor};
use disvoice_protocol::companion::{CompanionFailure, CompanionFault, CompanionHealth};
use disvoice_protocol::{PlaybackCount, PlaybackSearch, PlaylistId, VideoId};
use futures_util::future::join_all;
use serde_json::json;

const VIDEO: &str = "-1B2c3D4e5F";

/// Writes its number and that of a child that never ends.
const WITH_A_CHILD: &str = "/bin/sleep 1000 &\nprintf '%s\\n' $$ $! >\"$here/pids\"\n";

fn video() -> VideoId {
    VideoId::new(VIDEO).unwrap()
}

fn text(text: &str) -> PlaybackSearch {
    PlaybackSearch::new(text).unwrap()
}

fn fault(extractor: &YtDlp) -> Option<CompanionFault> {
    match &*extractor.health().borrow() {
        CompanionHealth::Ready { .. } => None,
        CompanionHealth::Degraded { reason, .. } => Some(*reason),
    }
}

/// Everything of the run is over: its processes and its folder.
async fn nothing_left(fake: &FakeYtDlp) {
    let pids = fake.pids();
    assert_eq!(pids.len(), 2);
    until("processes killed", || !pids.iter().any(|pid| alive(*pid))).await;
    until("folder removed", || fake.folders() == 0).await;
}

/// F547: a hostile text is one argument, after `--`, and nothing of it runs.
#[tokio::test]
async fn hostile_searches_reach_yt_dlp_as_one_argument() {
    let fake = FakeYtDlp::new(&says(&json!({"entries": []})));
    let extractor = fake.extractor().await;
    let hostile = [
        "--exec=/usr/bin/touch pwned",
        "-- --config-locations /etc",
        "$(/usr/bin/touch pwned) `/usr/bin/touch pwned` ; /usr/bin/touch pwned",
        "' \" \\ | & > pwned * ~ %(title)s \u{1F3B5}",
        "https://192.0.2.7/x",
    ];
    for hostile in hostile {
        let results = extractor.search(&text(hostile)).await.unwrap();
        assert_eq!(results.as_slice(), []);
    }
    let mut targets: Vec<String> = fake
        .runs()
        .into_iter()
        .map(|mut run| {
            let target = run.pop().unwrap();
            assert_eq!(run.pop().unwrap(), "--");
            assert!(run.iter().any(|argument| argument == "--ignore-config"));
            assert!(run.iter().all(|argument| argument.starts_with("--")));
            target
        })
        .collect();
    targets.sort();
    let mut wanted = hostile.map(|hostile| format!("ytsearch10:{hostile}"));
    wanted.sort();
    assert_eq!(targets, wanted);
    assert_eq!(fake.noted("pwned"), "");
    assert_eq!(fake.folders(), 0);
}

/// F547: nothing of the environment of the program, a folder of its own,
/// and its limits, the number of processes included.
#[tokio::test]
async fn yt_dlp_runs_alone_and_limited() {
    // The shells do not agree on the name of this limit.
    let processes = if cfg!(target_os = "linux") {
        "/bin/grep 'Max processes' /proc/self/limits"
    } else {
        "ulimit -u"
    };
    let fake = FakeYtDlp::new(&format!(
        "/usr/bin/env >\"$here/environment\"\npwd >\"$here/folder\"\n\
         /bin/ls -A >\"$here/files\"\nulimit -d >\"$here/memory\"\n\
         ulimit -c >\"$here/core\"\n{processes} >\"$here/processes\"\n{}",
        describes(VIDEO, "A song")
    ));
    // Far above what this account already runs, below what it may.
    let limits = RunLimits {
        processes: Some(2_000),
        ..RunLimits::default()
    };
    let extractor = fake.extractor_with(limits, None).await;
    let found = extractor.describe(&video()).await.unwrap();
    assert_eq!(found.title.as_str(), "A song");
    assert_eq!(found.duration_ms.get(), 212_000);

    let environment = fake.noted("environment");
    // The tests have it, `yt-dlp` does not.
    assert!(std::env::var_os("CARGO_MANIFEST_DIR").is_some());
    let allowed = ["HOME", "TMPDIR", "PATH", "LANG", "PYTHONUTF8"];
    // Added by the shell of the fake.
    let shell = ["PWD", "OLDPWD", "SHLVL", "_", "__CF_USER_TEXT_ENCODING"];
    for line in environment.lines() {
        let name = line.split('=').next().unwrap();
        assert!(allowed.contains(&name) || shell.contains(&name), "{line}");
    }
    assert!(environment.contains("PATH=/nonexistent"));
    let folder = fake.noted("folder");
    let work = std::fs::canonicalize(fake.work()).unwrap();
    let folder = Path::new(folder.trim());
    assert!(folder.starts_with(&work) || folder.starts_with(fake.work()));
    assert_ne!(folder, work);
    assert_eq!(fake.noted("files"), "");
    if cfg!(target_os = "linux") {
        assert_eq!(fake.noted("memory").trim(), "262144");
    }
    assert_eq!(fake.noted("core").trim(), "0");
    let processes = fake.noted("processes");
    let both = processes.split_whitespace().filter(|word| *word == "2000");
    let expected = if cfg!(target_os = "linux") { 2 } else { 1 };
    assert_eq!(both.count(), expected, "{processes}");
}

#[tokio::test]
async fn a_large_file_is_cut() {
    let fake = FakeYtDlp::new(&format!(
        "/bin/dd if=/dev/zero of=big bs=1048576 count=64 2>/dev/null\n\
         /usr/bin/wc -c <big >\"$here/size\"\n{}",
        describes(VIDEO, "A song")
    ));
    let extractor = fake.extractor().await;
    extractor.describe(&video()).await.unwrap();
    assert_eq!(fake.noted("size").trim(), (32 << 20).to_string());
}

/// macOS has no such limit.
#[cfg(target_os = "linux")]
#[tokio::test]
async fn too_much_memory_is_refused() {
    let fake = FakeYtDlp::new("x=0123456789\nwhile :; do x=$x$x; done\n");
    let limits = RunLimits {
        memory: 64 << 20,
        ..RunLimits::default()
    };
    let extractor = fake.extractor_with(limits, None).await;
    let started = Instant::now();
    assert!(extractor.describe(&video()).await.is_err());
    assert!(started.elapsed() < limits.duration);
}

#[tokio::test]
async fn a_slow_answer_is_waited_for() {
    let fake = FakeYtDlp::new(&format!("/bin/sleep 0.5\n{}", describes(VIDEO, "A song")));
    let extractor = fake.extractor().await;
    let found = extractor.describe(&video()).await.unwrap();
    assert_eq!(found.title.as_str(), "A song");
}

/// Killed with its children at the end of its time.
#[tokio::test]
async fn a_stuck_run_is_killed_whole() {
    let fake = FakeYtDlp::new(&format!("{WITH_A_CHILD}wait\n"));
    let extractor = fake.extractor_for(5_000).await;
    let answer = soon("stopped", extractor.describe(&video())).await;
    assert_eq!(answer, Err(CompanionFailure::YoutubeUnavailable));
    nothing_left(&fake).await;
}

/// A child that stays behind neither delays the answer nor survives it.
#[tokio::test]
async fn a_child_left_behind_is_killed() {
    let behaviour = format!("{WITH_A_CHILD}{}", describes(VIDEO, "A song"));
    let fake = FakeYtDlp::new(&behaviour);
    let extractor = fake.extractor().await;
    let started = Instant::now();
    extractor.describe(&video()).await.unwrap();
    assert!(started.elapsed() < RunLimits::default().duration);
    nothing_left(&fake).await;
}

/// F547: an endless output is cut long before the time limit.
#[tokio::test]
async fn an_endless_output_is_cut() {
    for output in ["", ">&2"] {
        let block = "x".repeat(4096);
        let endless = format!("while :; do printf '%s' {block} {output}; done\n");
        let fake = FakeYtDlp::new(&format!("{WITH_A_CHILD}{endless}"));
        let extractor = fake.extractor().await;
        let started = Instant::now();
        let answer = extractor.describe(&video()).await;
        assert_eq!(answer, Err(CompanionFailure::Internal));
        assert!(started.elapsed() < RunLimits::default().duration);
        nothing_left(&fake).await;
    }
}

/// The server is gone: what it asked for stops.
#[tokio::test]
async fn an_abandoned_request_is_killed() {
    let fake = FakeYtDlp::new(&format!("{WITH_A_CHILD}wait\n"));
    // Its time limit is not what stops it.
    let extractor = fake.extractor_for(1_000_000).await;
    let asked = video();
    let request = extractor.describe(&asked);
    tokio::select! {
        answer = request => panic!("{answer:?}"),
        () = until("started", || fake.pids().len() == 2) => {}
    }
    nothing_left(&fake).await;
}

/// F547: three runs at a time, whatever is asked.
#[tokio::test]
async fn runs_wait_for_a_place() {
    let fake = FakeYtDlp::new(&format!(
        "echo 1 >>\"$here/log\"\n\
         while ! [ -e \"$here/go\" ]; do /bin/sleep 0.05; done\n\
         echo -1 >>\"$here/log\"\n{}",
        says(&json!({"entries": []}))
    ));
    let extractor = fake.extractor().await;
    let search = text("a song");
    let searches = join_all((0..8).map(|_| extractor.search(&search)));
    let lines = || fake.noted("log").lines().count();
    let watch = async {
        until("three runs", || lines() == 3).await;
        tokio::time::sleep(Duration::from_millis(500)).await;
        assert_eq!(lines(), 3);
        fake.note("go");
    };
    let (results, ()) = tokio::join!(searches, watch);
    assert!(results.iter().all(Result::is_ok));
    let (mut running, mut most) = (0, 0);
    for line in fake.noted("log").lines() {
        running += line.parse::<i32>().unwrap();
        most = most.max(running);
    }
    assert_eq!((lines(), running, most), (16, 0, 3));
}

#[tokio::test]
async fn a_playlist_is_read_in_one_run() {
    let entries: Vec<_> = (0..200)
        .map(|n| json!({"id": format!("aaaaaaaa{n:03}"), "title": "x", "duration": 60}))
        .collect();
    let playlist = json!({"title": "My songs", "entries": entries, "playlist_count": 480});
    let fake = FakeYtDlp::new(&says(&playlist));
    let extractor = fake.extractor().await;
    let id = PlaylistId::new("PL-x").unwrap();
    let limit = PlaybackCount::new(200).unwrap();
    let listing = extractor.list(&id, limit).await.unwrap();
    assert_eq!(listing.videos.len(), 200);
    assert_eq!(listing.videos[199].video_id.as_str(), "aaaaaaaa199");
    assert_eq!(listing.title.unwrap().as_str(), "My songs");
    assert_eq!(listing.total, 480);
    let runs = fake.runs();
    assert_eq!(runs.len(), 1);
    let target = "https://www.youtube.com/playlist?list=PL-x";
    assert_eq!(runs[0].last().unwrap(), target);
}

/// F520, F546: a private video is an answer, a refusal of the address is
/// said with the time to wait.
#[tokio::test]
async fn failures_have_their_reason() {
    let private = FakeYtDlp::new(&fails("[youtube] a: Private video"));
    let extractor = private.extractor().await;
    let answer = extractor.describe(&video()).await;
    assert_eq!(answer, Err(CompanionFailure::NotFound));
    assert_eq!(fault(&extractor), None);
    assert_eq!(extractor.refusal().left(), None);

    let bot = "[youtube] a: Sign in to confirm you are not a bot";
    let refused = FakeYtDlp::new(&fails(bot));
    let extractor = refused.extractor().await;
    let answer = extractor.describe(&video()).await;
    let Err(CompanionFailure::AddressRefused { retry_in_ms }) = answer else {
        panic!("refused expected: {answer:?}");
    };
    assert!((590_000..=600_000).contains(&retry_in_ms.get()));
    assert!(extractor.refusal().left() <= Some(retry_in_ms));
    // Nothing is held against `yt-dlp`.
    assert_eq!(fault(&extractor), None);
}

/// The engine of the admin is a last resort, for what it can change.
#[tokio::test]
async fn the_engine_is_tried_last() {
    let engine: Engine = "deno:/usr/bin/deno".parse().unwrap();
    let with_engine = format!(
        "case \"$*\" in *--js-runtimes=deno:/usr/bin/deno*) {} exit 0;; esac\n",
        describes(VIDEO, "A song").trim_end().to_owned() + ";"
    );
    let refused = fails("[youtube] a: Requested format is not available");
    let fake = FakeYtDlp::new(&format!("{with_engine}{refused}"));
    let limits = RunLimits::default();
    let extractor = fake.extractor_with(limits, Some(engine.clone())).await;
    extractor.describe(&video()).await.unwrap();
    assert_eq!(fake.runs().len(), 2);

    let without = fake.extractor().await;
    let answer = without.describe(&video()).await;
    assert_eq!(answer, Err(CompanionFailure::UnsupportedAudio));
    assert_eq!(fake.runs().len(), 3);

    let private = fails("[youtube] a: Private video");
    let fake = FakeYtDlp::new(&format!("{with_engine}{private}"));
    let extractor = fake.extractor_with(limits, Some(engine)).await;
    let answer = extractor.describe(&video()).await;
    assert_eq!(answer, Err(CompanionFailure::NotFound));
    assert_eq!(fake.runs().len(), 1);
}

/// The second try never makes the answer worse: a precise reason is kept, a
/// vague one or none leaves that of the first.
#[tokio::test]
async fn a_failing_engine_keeps_the_best_reason() {
    let engine: Engine = "deno:/usr/bin/deno".parse().unwrap();
    let refused = fails("[youtube] a: Requested format is not available");
    let limits = RunLimits {
        duration: Duration::from_secs(5),
        ..RunLimits::default()
    };
    for (second, failure) in [
        (
            fails("[youtube] a: Sign in to confirm your age"),
            CompanionFailure::AdultsOnly,
        ),
        (
            fails("[youtube] a: Something new"),
            CompanionFailure::UnsupportedAudio,
        ),
        (
            "/bin/sleep 1000\n".to_owned(),
            CompanionFailure::UnsupportedAudio,
        ),
    ] {
        let second = second.trim_end().replace('\n', "; ");
        let fake = FakeYtDlp::new(&format!(
            "case \"$*\" in *--js-runtimes=*) {second};; esac\n{refused}"
        ));
        let extractor = fake.extractor_with(limits, Some(engine.clone())).await;
        assert_eq!(extractor.describe(&video()).await, Err(failure), "{second}");
        assert_eq!(fake.runs().len(), 2);
    }
}

/// F546: without a `yt-dlp` that runs, the program says so and answers all
/// the same; a bad one never replaces a good one.
#[tokio::test]
async fn a_yt_dlp_that_does_not_run_is_not_used() {
    let fake = FakeYtDlp::new(&describes(VIDEO, "A song"));
    let extractor = fake.nothing_installed(RunLimits::default(), None);
    assert_eq!(fault(&extractor), Some(CompanionFault::ExtractorMissing));
    let answer = extractor.describe(&video()).await;
    assert_eq!(answer, Err(CompanionFailure::Internal));

    let missing = extractor.install(Path::new("/nonexistent/yt-dlp")).await;
    assert!(matches!(missing, Err(InstallError::Broken(_))));
    let mute = extractor.install(Path::new("/bin/echo")).await;
    assert!(matches!(mute, Err(InstallError::NoVersion)));
    assert_eq!(fault(&extractor), Some(CompanionFault::ExtractorMissing));

    let version = extractor.install(&fake.executable()).await.unwrap();
    assert_eq!(version.as_str(), "2026.12.22.232701");
    assert_eq!(fault(&extractor), None);
    extractor.install(Path::new("/bin/echo")).await.unwrap_err();
    extractor.describe(&video()).await.unwrap();
}

/// A change of version does not touch the runs in progress.
#[tokio::test]
async fn a_new_version_leaves_the_runs_in_progress() {
    let old = FakeYtDlp::new(&format!("/bin/sleep 1\n{}", describes(VIDEO, "Old")));
    let new = FakeYtDlp::new(&describes(VIDEO, "New"));
    let extractor = old.extractor().await;
    let asked = video();
    let change = async {
        until("started", || !old.runs().is_empty()).await;
        extractor.install(&new.executable()).await.unwrap();
    };
    let (first, ()) = tokio::join!(extractor.describe(&asked), change);
    assert_eq!(first.unwrap().title.as_str(), "Old");
    let second = extractor.describe(&asked).await.unwrap();
    assert_eq!(second.title.as_str(), "New");
}
