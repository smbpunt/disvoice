//! YouTube refuses the address of this machine (F564): real processes on a
//! fake `yt-dlp` that notes each of its runs, and a clock the tests move.

mod common;

use std::time::Duration;

use common::clock::later;
use common::yt_dlp::{FakeYtDlp, describes, fails, plays, says};
use common::{soon, until, webm};
use disvoice_music::Extractor;
use disvoice_music::ytdlp::{RunLimits, YtDlp};
use disvoice_protocol::companion::CompanionFailure;
use disvoice_protocol::{PlaybackCount, PlaybackSearch, PlaylistId, VideoId};
use futures_util::future::join_all;
use serde_json::json;
use tokio::sync::mpsc;

const VIDEO: &str = "-1B2c3D4e5F";
const MINUTE: Duration = Duration::from_secs(60);
const SECOND: Duration = Duration::from_secs(1);

const REFUSAL: &str = "[youtube] a: Sign in to confirm you are not a bot";

/// Behaviour that waits for the test, before the rest.
const WAITS: &str = "while ! [ -e \"$here/go\" ]; do /bin/sleep 0.05; done\n";

fn video() -> VideoId {
    VideoId::new(VIDEO).unwrap()
}

fn found_nothing() -> String {
    says(&json!({"entries": []}))
}

async fn search(extractor: &YtDlp) -> Result<(), CompanionFailure> {
    let text = PlaybackSearch::new("a song").unwrap();
    soon("a search", extractor.search(&text)).await.map(drop)
}

/// Downloads the sound of the video, and forgets it.
async fn sound(extractor: &YtDlp) -> Result<(), CompanionFailure> {
    let (parts, mut received) = mpsc::channel(4);
    let asked = video();
    let read = async { while received.recv().await.is_some() {} };
    let both = async { tokio::join!(extractor.sound(&asked, parts), read) };
    soon("the end of the sound", both).await.0
}

/// Asks for one thing of each kind.
async fn everything(extractor: &YtDlp) -> [Result<(), CompanionFailure>; 4] {
    let playlist = PlaylistId::new("PL-x").unwrap();
    let limit = PlaybackCount::new(200).unwrap();
    [
        extractor.describe(&video()).await.map(drop),
        search(extractor).await,
        extractor.list(&playlist, limit).await.map(drop),
        sound(extractor).await,
    ]
}

/// Is it a refusal, with this many minutes left, but for a few seconds?
#[track_caller]
fn assert_refused(answer: Result<(), CompanionFailure>, minutes: u64) {
    let Err(CompanionFailure::AddressRefused { retry_in_ms }) = answer else {
        panic!("refused expected: {answer:?}");
    };
    let (left, expected) = (retry_in_ms.get(), minutes * 60_000);
    assert!((expected - 20_000..=expected).contains(&left), "{left}");
}

/// F564: nothing leaves during the wait, whatever is asked; 10 minutes, then
/// 30, then 10 again once a request succeeds.
#[tokio::test]
async fn nothing_is_asked_during_the_wait() {
    let fake = FakeYtDlp::new(&fails(REFUSAL));
    let extractor = fake.extractor().await;
    let mut runs = 0;
    for minutes in [10, 30, 30] {
        assert_refused(search(&extractor).await, minutes);
        runs += 1;
        for answer in everything(&extractor).await {
            assert_refused(answer, minutes);
        }
        later(minutes as u32 * MINUTE - 20 * SECOND).await;
        assert!(search(&extractor).await.is_err());
        assert_eq!(fake.runs().len(), runs);
        later(20 * SECOND).await;
        assert_eq!(extractor.refusal().left(), None);
    }
    fake.becomes(&found_nothing());
    search(&extractor).await.unwrap();
    fake.becomes(&fails(REFUSAL));
    assert_refused(search(&extractor).await, 10);
    assert_eq!(fake.runs().len(), runs + 2);
}

/// F564, required: those that wait for a place when YouTube refuses do not
/// leave, and three refusals at the same time are one wait of 10 minutes.
#[tokio::test]
async fn what_waits_for_a_place_does_not_leave_after_a_refusal() {
    let fake = FakeYtDlp::new(&format!("{WAITS}{}", fails(REFUSAL)));
    let extractor = fake.extractor().await;
    let searches = join_all((0..20).map(|_| search(&extractor)));
    let go = async {
        until("three runs", || fake.runs().len() == 3).await;
        fake.note("go");
    };
    let (answers, ()) = tokio::join!(searches, go);
    for answer in answers {
        assert_refused(answer, 10);
    }
    assert_eq!(fake.runs().len(), 3);
}

/// F564, required: five refusals at the same time, one wait of 10 minutes. The
/// sounds that wait for a place do not leave either.
#[tokio::test]
async fn five_refusals_at_the_same_time_are_one() {
    let refused = "echo 'ERROR: unable to download: HTTP Error 429: Too Many Requests' >&2; exit 1";
    let fake = FakeYtDlp::new(&plays(
        &format!("{WAITS}{refused}"),
        &describes(VIDEO, "A song"),
    ));
    let extractor = fake.extractor().await;
    let sounds = join_all((0..8).map(|_| sound(&extractor)));
    let go = async {
        until("eight described, five downloads", || {
            fake.descriptions_and_sounds() == (8, 5)
        })
        .await;
        fake.note("go");
    };
    let (answers, ()) = tokio::join!(sounds, go);
    for answer in answers {
        assert_refused(answer, 10);
    }
    assert_eq!(fake.descriptions_and_sounds(), (8, 5));
    later(10 * MINUTE).await;
    fake.becomes(&fails(REFUSAL));
    assert_refused(search(&extractor).await, 30);
}

/// F564, required: after the wait, one request goes first, and the others wait
/// for what it says.
#[tokio::test]
async fn one_request_goes_first_after_the_wait() {
    for (then, runs) in [(found_nothing(), 6), (fails(REFUSAL), 1)] {
        let fake = FakeYtDlp::new(&fails(REFUSAL));
        let extractor = fake.extractor().await;
        assert_refused(search(&extractor).await, 10);
        later(10 * MINUTE).await;
        fake.becomes(&format!("{WAITS}{then}"));
        let searches = join_all((0..6).map(|_| search(&extractor)));
        let watch = async {
            until("the first one", || fake.runs().len() == 2).await;
            tokio::time::sleep(Duration::from_millis(500)).await;
            assert_eq!(fake.runs().len(), 2);
            fake.note("go");
        };
        let (answers, ()) = tokio::join!(searches, watch);
        for answer in answers {
            if runs == 1 {
                assert_refused(answer, 30);
            } else {
                answer.unwrap();
            }
        }
        assert_eq!(fake.runs().len(), 1 + runs);
    }
}

/// F564, required: a restart changes nothing to the wait, nor to what follows.
#[tokio::test]
async fn a_restart_does_not_end_the_wait() {
    let fake = FakeYtDlp::new(&fails(REFUSAL));
    assert_refused(search(&fake.extractor().await).await, 10);
    later(4 * MINUTE).await;
    let extractor = fake.extractor().await;
    assert_refused(search(&extractor).await, 6);
    assert_eq!(fake.runs().len(), 1);
    later(6 * MINUTE).await;
    let extractor = fake.extractor().await;
    assert_refused(search(&extractor).await, 30);
    assert_eq!(fake.runs().len(), 2);
}

/// F564: a sound on its way goes on, and does not end the wait.
#[tokio::test]
async fn a_download_in_progress_goes_on() {
    let playing = plays(
        &format!("{WAITS}/bin/cat \"$here/sound\""),
        &describes(VIDEO, "A song"),
    );
    let fake = FakeYtDlp::new(&playing);
    fake.put("sound", &webm::file(100));
    let extractor = fake.extractor().await;
    let refused = async {
        until("the download", || fake.descriptions_and_sounds() == (1, 1)).await;
        fake.becomes(&fails(REFUSAL));
        assert_refused(search(&extractor).await, 10);
        fake.note("go");
    };
    let (sound, ()) = tokio::join!(sound(&extractor), refused);
    sound.unwrap();
    assert_refused(search(&extractor).await, 10);
    assert_eq!(fake.runs().len(), 3);
}

/// F564: after the wait, a video already described is described again before
/// its sound: the others do not wait for the end of a download.
#[tokio::test]
async fn a_description_goes_before_a_sound_after_the_wait() {
    let answers = plays("/bin/cat \"$here/sound\"", &describes(VIDEO, "A song"));
    let fake = FakeYtDlp::new(&answers);
    fake.put("sound", &webm::file(100));
    let extractor = fake.extractor().await;
    extractor.describe(&video()).await.unwrap();
    fake.becomes(&fails(REFUSAL));
    assert_refused(search(&extractor).await, 10);
    later(10 * MINUTE).await;
    fake.becomes(&answers);
    sound(&extractor).await.unwrap();
    // The search counts as a description.
    assert_eq!(fake.descriptions_and_sounds(), (3, 1));
}

/// F564: a refusal can be a warning only, `yt-dlp` ending well or not.
#[tokio::test]
async fn a_refusal_said_in_a_warning_counts() {
    let warning = "echo 'WARNING: [youtube] a: HTTP Error 429: Too Many Requests' >&2\n";
    let known = says(&json!({"id": VIDEO, "title": "x", "duration": 60}));
    for answer in [known, fails("[youtube] a: Something new")] {
        let fake = FakeYtDlp::new(&format!("{warning}{answer}"));
        let extractor = fake.extractor().await;
        let described = extractor.describe(&video()).await;
        assert_refused(described.map(drop), 10);
    }
    // It went through at the second try.
    let answer = describes(VIDEO, "A song");
    let fake = FakeYtDlp::new(&format!("{warning}{answer}"));
    let extractor = fake.extractor().await;
    extractor.describe(&video()).await.unwrap();
    assert_eq!(extractor.refusal().left(), None);
}

/// F564: YouTube refuses, then keeps silent: what was said before the end of
/// the time counts.
#[tokio::test]
async fn a_refusal_followed_by_silence_counts() {
    let refused = "echo 'WARNING: [youtube] a: HTTP Error 429: Too Many Requests' >&2\n\
                   /bin/sleep 1000\n";
    let limits = RunLimits {
        duration: Duration::from_secs(4),
        ..RunLimits::default()
    };
    let fake = FakeYtDlp::new(refused);
    let extractor = fake.extractor_with(limits, None).await;
    assert_refused(search(&extractor).await, 10);

    let fake = FakeYtDlp::new(&plays(refused, &describes(VIDEO, "A song")));
    let extractor = fake.extractor_with(limits, None).await;
    assert_refused(sound(&extractor).await, 10);
    assert_eq!(fake.descriptions_and_sounds(), (1, 1));
}

/// F547, F564: a member who looks for the words of a refusal does not stop the
/// music of everyone when the search fails for another reason.
#[tokio::test]
async fn the_words_of_a_search_are_not_a_refusal() {
    let failure = fails("[youtube:search] not a bot captcha: Unable to download API page");
    let fake = FakeYtDlp::new(&failure);
    let extractor = fake.extractor().await;
    let text = PlaybackSearch::new("not a bot captcha").unwrap();
    let answer = extractor.search(&text).await;
    assert_eq!(answer, Err(CompanionFailure::YoutubeUnavailable));
    assert_eq!(extractor.refusal().left(), None);
}

/// F564: a request given up, or that says nothing of the address, leaves its
/// turn to the next one.
#[tokio::test]
async fn a_first_request_that_says_nothing_leaves_its_turn() {
    let fake = FakeYtDlp::new(&fails(REFUSAL));
    let limits = RunLimits {
        duration: Duration::from_secs(5),
        ..RunLimits::default()
    };
    let extractor = fake.extractor_with(limits, None).await;
    assert_refused(search(&extractor).await, 10);
    later(10 * MINUTE).await;
    fake.becomes("/bin/sleep 1000\n");
    tokio::select! {
        answer = search(&extractor) => panic!("{answer:?}"),
        () = until("the first one", || fake.runs().len() == 2) => {}
    }
    let too_long = search(&extractor).await;
    assert_eq!(too_long, Err(CompanionFailure::YoutubeUnavailable));
    fake.becomes(&found_nothing());
    search(&extractor).await.unwrap();
    assert_eq!(fake.runs().len(), 4);
}
