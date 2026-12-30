//! F591: who stays in a voice channel hears everyone who comes, however many
//! came before, on a real server on loopback.

mod common;
mod voice_common;

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use voice_common::{Speaker, start};

/// Frames that say an arrival is heard.
const HEARD: usize = 3;

/// Longest wait for these frames: beyond, there will be none.
const PATIENCE: Duration = Duration::from_secs(10);

/// What a run of arrivals measured.
struct Measured {
    /// Wait of each arrival until it was heard, shortest first.
    waits: Vec<Duration>,
    /// Length of the last offer to who stayed.
    last_offer: usize,
}

/// Someone stays while two people take turns in the channel, `arrivals` times
/// in all; each must be heard. `run_until` checks that no voice comes under the
/// name of the other.
async fn come_and_go(arrivals: usize) -> Measured {
    let server = start().await;
    let mut resident = Speaker::join(&server, "resident", server.lobby).await;
    resident.settle().await;
    let mut passers = [
        Speaker::join(&server, "one", server.other).await,
        Speaker::join(&server, "two", server.other).await,
    ];
    let mut waits = Vec::new();
    for arrival in 1..=arrivals {
        let passer = &mut passers[arrival % 2];
        let id = passer.member.user_id;
        resident.received.clear();
        let start = Instant::now();
        passer.rejoin(server.lobby).await;
        let heard = AtomicBool::new(false);
        tokio::join!(
            resident.run_until(PATIENCE, |resident| {
                let enough = resident.received.get(&id).copied() >= Some(HEARD);
                heard.store(enough, Ordering::SeqCst);
                enough
            }),
            passer.run_until(PATIENCE, |_| heard.load(Ordering::SeqCst)),
        );
        assert!(heard.into_inner(), "arrival {arrival} is not heard");
        waits.push(start.elapsed());
        passer.leave().await;
    }
    waits.sort();
    let last_offer = resident.last_offer;
    Measured { waits, last_offer }
}

/// The 70th to come is heard like the first.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn seventy_arrivals_are_all_heard() {
    let measured = come_and_go(70).await;
    assert_eq!(measured.waits.len(), 70);
}

/// Measure of the V1.15: a thousand arrivals, one at a time.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "measure, several minutes"]
async fn a_thousand_arrivals_leave_a_small_offer() {
    let Measured { waits, last_offer } = come_and_go(1000).await;
    let (median, longest) = (waits[waits.len() / 2], waits[waits.len() - 1]);
    println!("last offer: {last_offer} characters; heard after {median:?}, {longest:?} at most");
    assert!(last_offer < 16 * 1024);
}
