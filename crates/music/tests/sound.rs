//! Downloads of sounds by real processes on a fake `yt-dlp` (F544, F547):
//! what it receives, the links YouTube refuses, and what stops it.

mod common;

use std::time::Duration;

use common::yt_dlp::{FakeYtDlp, alive, describes, fails, plays};
use common::{soon, until, webm};
use disvoice_music::ytdlp::{RunLimits, YtDlp};
use disvoice_music::{Engine, Extractor, SoundPart};
use disvoice_protocol::companion::{CompanionFailure, CompanionFault, CompanionHealth};
use disvoice_protocol::{PlaybackSearch, VideoId};
use futures_util::future::join_all;
use tokio::sync::mpsc;

const VIDEO: &str = "-1B2c3D4e5F";

/// Behaviour that gives the file of the test.
const GIVES: &str = "/bin/cat \"$here/sound\"";

/// Behaviour of a link that YouTube refuses.
const REFUSED: &str =
    "{ echo 'ERROR: unable to download video data: HTTP Error 403: Forbidden' >&2; exit 1; }";

/// Writes its number and that of a child that never ends.
const WITH_A_CHILD: &str = "/bin/sleep 1000 &\nprintf '%s\\n' $$ $! >\"$here/pids\"\n";

fn video() -> VideoId {
    VideoId::new(VIDEO).unwrap()
}

/// A `yt-dlp` that knows the video, and does this for its sound.
fn fake(sound: &str) -> FakeYtDlp {
    let fake = FakeYtDlp::new(&plays(sound, &describes(VIDEO, "A song")));
    fake.put("sound", &webm::file(100));
    fake
}

/// What a download gives: the bytes of each start, and its end.
async fn download(extractor: &YtDlp) -> (Vec<Vec<u8>>, Result<(), CompanionFailure>) {
    let (parts, mut received) = mpsc::channel(2);
    let asked = video();
    let read = async {
        let mut files = Vec::new();
        while let Some(part) = received.recv().await {
            match part {
                SoundPart::Start(duration) => {
                    assert_eq!(duration.get(), 212_000);
                    files.push(Vec::new());
                }
                SoundPart::Bytes(bytes) => files.last_mut().unwrap().extend(bytes),
            }
        }
        files
    };
    let both = async { tokio::join!(read, extractor.sound(&asked, parts)) };
    soon("the end of the download", both).await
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

/// The description just asked serves again: one request to YouTube, and the
/// signed links go through a private file that does not stay.
#[tokio::test]
async fn a_described_video_is_not_described_again() {
    let fake = fake(&format!(
        "/bin/cat info.json >\"$here/info\"\n/bin/ls -l info.json >\"$here/mode\"\n{GIVES}"
    ));
    let extractor = fake.extractor().await;
    extractor.describe(&video()).await.unwrap();
    let (files, end) = download(&extractor).await;
    assert_eq!((files, end), (vec![webm::file(100)], Ok(())));
    assert_eq!(fake.descriptions_and_sounds(), (1, 1));
    assert!(fake.noted("info").contains(VIDEO));
    assert!(fake.noted("mode").starts_with("-rw-------"));
    assert_eq!(fake.folders(), 0);

    // It serves once: its link is old the next time.
    download(&extractor).await.1.unwrap();
    assert_eq!(fake.descriptions_and_sounds(), (2, 2));
}

/// T203: a quarter of the links are refused, a new one works. Refused in the
/// middle, the file starts again.
#[tokio::test]
async fn a_refused_link_is_asked_again() {
    let fake = fake(&format!(
        "case $try in 1) {REFUSED};; 2) /usr/bin/head -c 5000 \"$here/sound\"; {REFUSED};; esac\n\
         {GIVES}"
    ));
    let extractor = fake.extractor().await;
    let (files, end) = download(&extractor).await;
    assert_eq!(end, Ok(()));
    let whole = webm::file(100);
    assert_eq!(files, [vec![], whole[..5_000].to_vec(), whole]);
    assert_eq!(fake.descriptions_and_sounds(), (3, 3));
    assert_eq!(fault(&extractor), None);
}

/// Three links at most, the description already known included, then the
/// engine of the admin if there is one.
#[tokio::test]
async fn a_link_always_refused_is_given_up() {
    let fake = fake(&format!("[ $try -lt 4 ] && {REFUSED}\n{GIVES}"));
    let extractor = fake.extractor().await;
    extractor.describe(&video()).await.unwrap();
    let (files, end) = download(&extractor).await;
    assert_eq!(end, Err(CompanionFailure::YoutubeUnavailable));
    // F564: refused links are not a refused address.
    assert_eq!(extractor.refusal().left(), None);
    assert_eq!(files.len(), 3);
    assert_eq!(fake.descriptions_and_sounds(), (3, 3));

    let engine: Engine = "deno:/usr/bin/deno".parse().unwrap();
    fake.put("tries", b"");
    let limits = RunLimits::default();
    let extractor = fake.extractor_with(limits, Some(engine)).await;
    let (files, end) = download(&extractor).await;
    assert_eq!((files.len(), end), (4, Ok(())));
    let runs = fake.runs();
    let scripted = |run: &&Vec<String>| run.iter().any(|a| a.starts_with("--js-runtimes="));
    let scripted: Vec<_> = runs.iter().filter(scripted).collect();
    assert_eq!(scripted.len(), 1);
    assert!(scripted[0].iter().any(|a| a == "--dump-single-json"));
}

/// F546: only `yt-dlp` failing counts, and what is not a refused link is not
/// tried again.
#[tokio::test]
async fn failures_are_said_once_and_counted() {
    let broken = fake("echo 'ERROR: Something new' >&2; exit 1");
    let extractor = broken.extractor().await;
    for _ in 0..3 {
        assert_eq!(fault(&extractor), None);
        let (_, end) = download(&extractor).await;
        assert_eq!(end, Err(CompanionFailure::YoutubeUnavailable));
    }
    assert_eq!(broken.descriptions_and_sounds(), (3, 3));
    // A description that works does not hide it.
    extractor.describe(&video()).await.unwrap();
    assert_eq!(fault(&extractor), Some(CompanionFault::ExtractorBroken));

    let private = FakeYtDlp::new(&fails("[youtube] a: Private video"));
    let extractor = private.extractor().await;
    let (files, end) = download(&extractor).await;
    assert_eq!((files, end), (vec![], Err(CompanionFailure::NotFound)));
    assert_eq!(private.descriptions_and_sounds(), (1, 0));
}

/// The end of the file is not enough: `yt-dlp` has to say that it is whole.
#[tokio::test]
async fn a_cut_download_is_not_a_success() {
    let fake = fake(&format!("{GIVES}\nexit 1"));
    let extractor = fake.extractor().await;
    let (files, end) = download(&extractor).await;
    assert_eq!(files, [webm::file(100)]);
    assert_eq!(end, Err(CompanionFailure::YoutubeUnavailable));
}

/// Nobody wants the sound any more: killed with its children, and nothing is
/// held against `yt-dlp`.
#[tokio::test]
async fn an_unwanted_download_is_killed() {
    // Endless, or silent.
    for sound in ["while :; do /bin/cat \"$here/sound\"; done", "wait"] {
        let fake = fake(&format!("{WITH_A_CHILD}{GIVES}\n{sound}"));
        let extractor = fake.extractor().await;
        let (parts, mut received) = mpsc::channel(1);
        let asked = video();
        let first =
            async { while !matches!(received.recv().await, Some(SoundPart::Bytes(_)) | None) {} };
        tokio::select! {
            end = extractor.sound(&asked, parts) => panic!("{end:?}"),
            () = soon("first bytes", first) => {}
        }
        nothing_left(&fake).await;
        assert_eq!(fault(&extractor), None);
    }
}

/// The one who receives leaves, without abandoning the download itself: it
/// ends, and nothing is held against `yt-dlp`.
#[tokio::test]
async fn a_download_nobody_receives_ends() {
    let fake = fake(&format!(
        "{WITH_A_CHILD}while :; do /bin/cat \"$here/sound\"; done"
    ));
    let extractor = fake.extractor().await;
    let asked = video();
    // As many as failures that would make it broken.
    for count in 1..=3 {
        let (parts, mut received) = mpsc::channel(1);
        let leave = async move {
            while !matches!(received.recv().await, Some(SoundPart::Bytes(_)) | None) {}
            drop(received);
        };
        let both = async { tokio::join!(extractor.sound(&asked, parts), leave) };
        let (end, ()) = soon("the end", both).await;
        assert_eq!(end, Err(CompanionFailure::Internal));
        nothing_left(&fake).await;
        assert_eq!(fake.descriptions_and_sounds(), (count, count));
    }
    assert_eq!(fault(&extractor), None);
}

/// Silent for too long, or endless: killed.
#[tokio::test]
async fn a_download_has_its_limits() {
    let silent = RunLimits {
        duration: Duration::from_secs(5),
        ..RunLimits::default()
    };
    let endless = RunLimits {
        sound: Duration::from_secs(4),
        ..RunLimits::default()
    };
    for (limits, sound) in [
        (silent, "wait"),
        // Its output closed, but still there.
        (silent, "exec >&-\nwait"),
        (endless, "while :; do echo; /bin/sleep 0.1; done"),
    ] {
        let fake = fake(&format!("{WITH_A_CHILD}{sound}"));
        let extractor = fake.extractor_with(limits, None).await;
        let (_, end) = download(&extractor).await;
        assert_eq!(end, Err(CompanionFailure::YoutubeUnavailable), "{sound}");
        nothing_left(&fake).await;
        assert_eq!(fake.descriptions_and_sounds(), (1, 1));
    }
}

/// F547: five sounds at a time, and a search never waits for them.
#[tokio::test]
async fn downloads_have_places_of_their_own() {
    let fake = fake(&format!(
        "echo 1 >>\"$here/log\"\n\
         while ! [ -e \"$here/go\" ]; do /bin/sleep 0.05; done\n\
         echo -1 >>\"$here/log\"\n{GIVES}"
    ));
    let extractor = fake.extractor().await;
    let lines = || fake.noted("log").lines().count();
    let downloads = join_all((0..7).map(|_| download(&extractor)));
    let watch = async {
        until("five downloads", || lines() == 5).await;
        // Its answer is not that of a search: only its delay matters here.
        let text = PlaybackSearch::new("a song").unwrap();
        let _ = soon("a search", extractor.search(&text)).await;
        assert_eq!(lines(), 5);
        fake.note("go");
    };
    let (ends, ()) = tokio::join!(downloads, watch);
    assert!(ends.iter().all(|(_, end)| end.is_ok()));
    let (mut running, mut most) = (0, 0);
    for line in fake.noted("log").lines() {
        running += line.parse::<i32>().unwrap();
        most = most.max(running);
    }
    assert_eq!((lines(), running, most), (14, 0, 5));
}
