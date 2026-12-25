use tokio::sync::mpsc;

use super::*;

const SECOND: Duration = Duration::from_secs(1);

fn seconds(count: u32) -> Duration {
    SECOND * count
}

fn silence() -> Silence {
    Silence::new(Keepalive::default().timeout)
}

/// The two clocks `count` seconds after `start`, the computer awake.
fn after(start: Moment, count: u32) -> Moment {
    Moment {
        at: start.at + seconds(count),
        clock: start.clock + seconds(count),
    }
}

#[test]
fn the_delay_starts_at_the_first_ping_left_unanswered() {
    let start = Moment::now();
    let mut silence = silence();
    assert_eq!(silence.deadline(), None);
    silence.pinged(after(start, 10), start.at);
    assert_eq!(silence.deadline(), Some(start.at + seconds(20)));
    // The next ping, at the very end of the delay, does not push it back.
    silence.pinged(after(start, 20), start.at);
    assert_eq!(silence.deadline(), Some(start.at + seconds(20)));
    assert!(!silence.is_lost(after(start, 19), start.at));
    assert!(silence.is_lost(after(start, 20), start.at));
}

#[test]
fn any_frame_since_the_ping_ends_the_delay() {
    let start = Moment::now();
    let mut silence = silence();
    silence.pinged(after(start, 10), start.at);
    let received = start.at + seconds(19);
    assert!(!silence.is_lost(after(start, 20), received));
    assert_eq!(silence.deadline(), None);
    // The next ping starts a delay of its own.
    silence.pinged(after(start, 20), received);
    assert_eq!(silence.deadline(), Some(start.at + seconds(30)));
}

/// An hour of sleep, seen by both clocks (Windows) or by the time of day
/// alone (macOS, Linux), a second before the end of the delay.
#[test]
fn a_sleep_gives_a_new_delay() {
    let start = Moment::now();
    let received = start.at;
    for awake in [seconds(3609), seconds(10)] {
        let mut silence = silence();
        silence.pinged(after(start, 1), received);
        let awake = Moment {
            at: after(start, 1).at + awake,
            clock: after(start, 3610).clock,
        };
        assert!(!silence.is_lost(awake, received));
        assert_eq!(silence.deadline(), Some(awake.at + seconds(10)));
        assert!(!silence.is_lost(after(awake, 9), received));
        assert!(silence.is_lost(after(awake, 10), received));
    }
}

/// The time of day set back or forward: the delay goes on, or once more.
#[test]
fn a_clock_set_during_the_delay_does_not_hide_a_silence() {
    let start = Moment::now();
    let received = start.at - SECOND;
    let set = |clock| Moment {
        at: start.at + seconds(10),
        clock,
    };
    let mut silence = silence();
    silence.pinged(start, received);
    assert!(silence.is_lost(set(start.clock - seconds(3600)), received));
    let forward = set(start.clock + seconds(3600));
    assert!(!silence.is_lost(forward, received));
    assert!(silence.is_lost(after(forward, 10), received));
}

/// Runs a heartbeat on simulated time for `long`, `answer` saying in how
/// long each ping (numbered from 0) is followed by a frame, if ever.
/// Returns after how long the connection was judged lost, if it was.
async fn lost_after(long: Duration, answer: impl Fn(u32) -> Option<Duration>) -> Option<Duration> {
    let start = Instant::now();
    let mut heartbeat = Heartbeat::new(Keepalive::default());
    let (frames, mut arriving) = mpsc::unbounded_channel();
    let (mut received, mut pings) = (start, 0);
    while start.elapsed() < long {
        tokio::select! {
            Some(()) = arriving.recv() => received = Instant::now(),
            beat = heartbeat.next() => match beat {
                Beat::Ping => {
                    heartbeat.silence.pinged(Moment::now(), received);
                    if let Some(delay) = answer(pings) {
                        let frames = frames.clone();
                        tokio::spawn(async move {
                            tokio::time::sleep(delay).await;
                            let _ = frames.send(());
                        });
                    }
                    pings += 1;
                }
                Beat::Deadline => {
                    if heartbeat.silence.is_lost(Moment::now(), received) {
                        return Some(start.elapsed());
                    }
                }
            },
        }
    }
    None
}

/// F08: the last frame may come right after a ping or right before one.
#[tokio::test(start_paused = true)]
async fn a_total_silence_is_seen_in_10_to_20_seconds() {
    let never = lost_after(seconds(60), |_| None).await;
    assert_eq!(never.map(|lost| lost.as_secs()), Some(20));
    for last in [1, 5, 9_900] {
        let last = Duration::from_millis(last);
        let answer = |ping| (ping < 3).then_some(last);
        let lost = lost_after(seconds(120), answer).await.expect("lost");
        // The last answered ping left at 30 s.
        let silent = lost - seconds(30) - last;
        assert!(silent >= seconds(10) && silent <= seconds(20), "{silent:?}");
    }
}

#[tokio::test(start_paused = true)]
async fn late_answers_do_not_cut() {
    let late = |ping: u32| Some(Duration::from_millis(9_000 + u64::from(ping % 9) * 100));
    assert_eq!(lost_after(seconds(3600), late).await, None);
}

/// A large download fills the link: no pong comes through for ten minutes,
/// but the server keeps sending something.
#[tokio::test(start_paused = true)]
async fn a_pong_held_back_by_a_transfer_does_not_cut() {
    let start = Instant::now();
    let mut heartbeat = Heartbeat::new(Keepalive::default());
    let mut messages = tokio::time::interval(seconds(9));
    let mut received = start;
    while start.elapsed() < seconds(600) {
        tokio::select! {
            _ = messages.tick() => received = Instant::now(),
            beat = heartbeat.next() => match beat {
                Beat::Ping => heartbeat.silence.pinged(Moment::now(), received),
                Beat::Deadline => {
                    assert!(!heartbeat.silence.is_lost(Moment::now(), received));
                }
            },
        }
    }
}

/// The cadence of the pings does not depend on the answers.
#[tokio::test(start_paused = true)]
async fn a_ping_leaves_every_ten_seconds() {
    let start = Instant::now();
    let mut heartbeat = Heartbeat::new(Keepalive::default());
    let mut pings = Vec::new();
    while pings.len() < 6 {
        match heartbeat.next().await {
            Beat::Ping => {
                pings.push(start.elapsed().as_secs());
                // Every other ping is answered at once.
                let answered = pings.len() % 2 == 0;
                let received = if answered { Instant::now() } else { start };
                heartbeat.silence.pinged(Moment::now(), received);
            }
            Beat::Deadline => {
                let _ = heartbeat.silence.is_lost(Moment::now(), Instant::now());
            }
        }
    }
    assert_eq!(pings, [10, 20, 30, 40, 50, 60]);
}
