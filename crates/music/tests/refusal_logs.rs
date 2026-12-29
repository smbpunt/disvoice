//! What the admin reads when YouTube refuses the address of this machine
//! (F565): real processes on a fake `yt-dlp`, and a clock the tests move.

mod common;

use std::time::Duration;

use common::clock::later;
use common::logs::Logs;
use common::yt_dlp::{FakeYtDlp, describes, fails, plays, says};
use common::{soon, until};
use disvoice_music::Extractor;
use disvoice_music::ytdlp::{RunLimits, YtDlp};
use disvoice_protocol::{PlaybackSearch, VideoId};
use futures_util::future::join_all;
use serde_json::json;
use tokio::sync::mpsc;

const VIDEO: &str = "-1B2c3D4e5F";
const SEARCH: &str = "private words";
const MINUTE: Duration = Duration::from_secs(60);

/// What `yt-dlp` said on 29/12/2026.
const SAID: &str = "Sign in to confirm you\u{2019}re not a bot. Use --cookies-from-browser or \
                    --cookies for the authentication. See https://github.com/yt-dlp/x for how";

/// Start of the line of a refusal.
const REFUSES: &str = "YouTube refuses the address of this machine";
const BOT: &str = "YouTube refuses the address of this machine \
                   (\"Sign in to confirm you're not a bot\"): nothing asked for 10 min\n";
const BOT_AGAIN: &str = "YouTube refuses the address of this machine \
                         (\"Sign in to confirm you're not a bot\"): nothing asked for 30 min\n";
const ADVICE: &str = "YouTube keeps refusing: if this program is on a Docker network, using the \
                      network of the machine could help (see \"Quand YouTube refuse\" in \
                      docs/MUSIC.md)\n";

fn refused() -> String {
    fails(&format!("[youtube] {VIDEO}: {SAID}"))
}

fn found_nothing() -> String {
    says(&json!({"entries": []}))
}

/// Does the search succeed?
async fn search(extractor: &YtDlp) -> bool {
    let text = PlaybackSearch::new(SEARCH).unwrap();
    let answer = soon("a search", extractor.search(&text)).await;
    answer.is_ok()
}

async fn sound(extractor: &YtDlp) -> bool {
    let (parts, mut received) = mpsc::channel(4);
    let asked = VideoId::new(VIDEO).unwrap();
    let read = async { while received.recv().await.is_some() {} };
    let both = async { tokio::join!(extractor.sound(&asked, parts), read) };
    soon("the end of the sound", both).await.0.is_ok()
}

/// Is `expected` in the logs, this many times?
#[track_caller]
fn assert_times(logs: &str, expected: &str, times: usize) {
    assert_eq!(
        logs.matches(expected).count(),
        times,
        "{expected} in {logs}"
    );
}

/// F565: the known words, whether they come in a warning, in an error or
/// before `yt-dlp` is stopped by its duration; nothing else of what it said.
#[tokio::test]
async fn a_refusal_is_written_with_its_known_words_only() {
    let logs = Logs::start();
    let warning = format!(
        "echo 'WARNING: [youtube] {VIDEO}: {SAID} 192.0.2.7 https://x/?sig=secretlink \
         {SEARCH}' >&2\n"
    );
    let limits = RunLimits {
        duration: Duration::from_secs(4),
        ..RunLimits::default()
    };
    for behaviour in [
        format!("{warning}{}", refused()),
        format!(
            "{warning}{}",
            fails(&format!("[youtube] a: Something new, {SEARCH}"))
        ),
        format!("{warning}/bin/sleep 1000\n"),
    ] {
        let fake = FakeYtDlp::new(&behaviour);
        let extractor = fake.extractor_with(limits, None).await;
        for _ in 0..3 {
            assert!(!search(&extractor).await);
        }
        let logs = logs.take();
        assert_times(&logs, BOT, 1);
        assert_times(&logs, "not a bot", 1);
        for hidden in [
            VIDEO,
            SEARCH,
            "cookies",
            "http",
            "192.0.2.7",
            "secretlink",
            "github",
        ] {
            assert_times(&logs, hidden, 0);
        }
    }
}

/// F565: five refusals at the same time, one line. The refusal of a sound has
/// its words too.
#[tokio::test]
async fn five_refusals_at_the_same_time_write_one_line() {
    let logs = Logs::start();
    let waits = "while ! [ -e \"$here/go\" ]; do /bin/sleep 0.05; done";
    let slowed = "echo 'ERROR: unable to download: HTTP Error 429: Too Many Requests' >&2; exit 1";
    let described = describes(VIDEO, "A song");
    let fake = FakeYtDlp::new(&plays(&format!("{waits}\n{slowed}"), &described));
    let extractor = fake.extractor().await;
    let sounds = join_all((0..5).map(|_| sound(&extractor)));
    let go = async {
        until("five downloads", || fake.descriptions_and_sounds().1 == 5).await;
        fake.note("go");
    };
    let (answers, ()) = tokio::join!(sounds, go);
    assert_eq!(answers, [false; 5]);
    let logs = logs.take();
    let line = format!("{REFUSES} (\"HTTP Error 429: Too Many Requests\"): nothing asked for 10");
    assert_times(&logs, &line, 1);
    assert_times(&logs, "Too Many Requests", 1);
    assert_times(&logs, ADVICE, 0);
}

/// F565: no advice at the first refusal, but at each one that follows.
#[tokio::test]
async fn the_advice_comes_with_the_second_refusal() {
    let logs = Logs::start();
    let fake = FakeYtDlp::new(&refused());
    let extractor = fake.extractor().await;
    assert!(!search(&extractor).await);
    let first = logs.take();
    assert_times(&first, BOT, 1);
    assert_times(&first, ADVICE, 0);
    for wait in [10, 30] {
        later(wait * MINUTE).await;
        assert!(!search(&extractor).await);
        let next = logs.take();
        assert_times(&next, BOT_AGAIN, 1);
        assert_times(&next, ADVICE, 1);
    }
}

/// F565: a search succeeds after the wait, then YouTube refuses again: with
/// the advice 29 minutes after the wait, without it after 31.
#[tokio::test]
async fn the_advice_comes_when_youtube_refuses_again_soon() {
    let logs = Logs::start();
    for (after, advice) in [(29, 1), (31, 0)] {
        let fake = FakeYtDlp::new(&refused());
        let extractor = fake.extractor().await;
        assert!(!search(&extractor).await);
        later(10 * MINUTE).await;
        fake.becomes(&found_nothing());
        assert!(search(&extractor).await);
        later(after * MINUTE).await;
        fake.becomes(&refused());
        logs.take();
        assert!(!search(&extractor).await);
        let logs = logs.take();
        assert_times(&logs, BOT, 1);
        assert_times(&logs, ADVICE, advice);
    }
}

/// F565 (#29): a wait in progress at the start is not said like a new
/// refusal; one that is over is not said.
#[tokio::test]
async fn a_wait_from_before_the_restart_is_said_as_such() {
    let logs = Logs::start();
    let fake = FakeYtDlp::new(&refused());
    assert!(!search(&fake.extractor().await).await);
    later(6 * MINUTE).await;
    logs.take();
    let extractor = fake.extractor().await;
    assert!(!search(&extractor).await);
    let restarted = logs.take();
    let kept = "YouTube refused this machine before the restart: nothing asked for 4 min more\n";
    assert_times(&restarted, kept, 1);
    assert_times(&restarted, REFUSES, 0);

    later(4 * MINUTE).await;
    let extractor = fake.extractor().await;
    assert_times(&logs.take(), "YouTube refuse", 0);
    // Nobody knows any more when it ended: once YouTube answers, it is
    // forgotten.
    fake.becomes(&found_nothing());
    assert!(search(&extractor).await);
    fake.becomes(&refused());
    assert!(!search(&extractor).await);
    let after = logs.take();
    assert_times(&after, BOT, 1);
    assert_times(&after, ADVICE, 0);
}
