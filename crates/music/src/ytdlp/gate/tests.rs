//! The gate with a stopped clock: the time of the day follows that of the
//! runtime.

use std::time::{SystemTime, UNIX_EPOCH};

use tempfile::TempDir;
use tokio::time::{advance, timeout};

use super::super::reason::Phrase;
use super::*;

const MINUTE: Duration = Duration::from_secs(60);

const REFUSAL: Heard = Heard::Refusal(Phrase::NOT_A_BOT);

struct Follows(Instant);

impl WallClock for Follows {
    fn now(&self) -> SystemTime {
        UNIX_EPOCH + Duration::from_secs(1_800_000_000) + self.0.elapsed()
    }
}

/// A data folder, whose program can be started again.
struct Machine {
    folder: TempDir,
    clock: Arc<Follows>,
}

impl Machine {
    fn new() -> Self {
        Self {
            folder: tempfile::tempdir().unwrap(),
            clock: Arc::new(Follows(Instant::now())),
        }
    }

    fn start(&self) -> Arc<Gate> {
        Gate::open(self.folder.path(), self.clock.clone())
    }
}

/// One request, answered so.
async fn hear(gate: &Arc<Gate>, heard: Heard) {
    gate.pass().await.ok().unwrap().heard(heard).await;
}

fn minutes_left(gate: &Gate) -> Option<u64> {
    let left = gate.refusal().left()?.get();
    assert_eq!(left % 60_000, 0, "{left}");
    Some(left / 60_000)
}

/// F564: the wait goes on after a restart, and the next refusal is the longer
/// one. An answer forgets everything.
#[tokio::test(start_paused = true)]
async fn a_restart_forgets_nothing() {
    let machine = Machine::new();
    let gate = machine.start();
    assert!(gate.is_open());
    hear(&gate, REFUSAL).await;
    assert_eq!(minutes_left(&gate), Some(10));

    advance(4 * MINUTE).await;
    let gate = machine.start();
    assert_eq!(minutes_left(&gate), Some(6));
    assert!(gate.pass().await.is_err());
    advance(6 * MINUTE).await;
    let gate = machine.start();
    assert_eq!(minutes_left(&gate), None);
    assert!(!gate.is_open());
    // Still alone, even though the wait ended before the restart.
    let alone = gate.pass().await.ok().unwrap();
    assert!(timeout(MINUTE, gate.pass()).await.is_err());
    alone.heard(REFUSAL).await;
    assert_eq!(minutes_left(&gate), Some(30));

    advance(30 * MINUTE).await;
    hear(&gate, Heard::Answer).await;
    let gate = machine.start();
    assert!(gate.is_open());
    hear(&gate, REFUSAL).await;
    assert_eq!(minutes_left(&machine.start()), Some(10));
}

/// F564: those that wait for the first answer leave after it, or not at all.
#[tokio::test(start_paused = true)]
async fn the_others_follow_the_first_one() {
    let machine = Machine::new();
    let gate = machine.start();
    for (heard, leave) in [
        (Heard::Answer, true),
        (REFUSAL, false),
        (Heard::Answer, true),
    ] {
        if gate.is_open() {
            hear(&gate, REFUSAL).await;
        }
        advance(30 * MINUTE).await;
        let first = gate.pass().await.ok().unwrap();
        let others = async { tokio::join!(gate.pass(), gate.pass()) };
        let answer = async {
            tokio::time::sleep(MINUTE).await;
            first.heard(heard).await;
        };
        let ((second, third), ()) = tokio::join!(others, answer);
        assert_eq!((second.is_ok(), third.is_ok()), (leave, leave), "{heard:?}");
    }

    // Abandoned, the first one leaves its turn.
    hear(&gate, REFUSAL).await;
    advance(10 * MINUTE).await;
    let first = gate.pass().await.ok().unwrap();
    let drops = async {
        tokio::time::sleep(MINUTE).await;
        drop(first);
    };
    let (second, ()) = tokio::join!(gate.pass(), drops);
    assert!(second.is_ok());
}

/// F546, F564: a wait is said when it starts and when it ends, once each, with
/// what is left of it.
#[tokio::test(start_paused = true)]
async fn a_wait_is_said_when_it_starts_and_when_it_ends() {
    let machine = Machine::new();
    let gate = machine.start();
    let mut watch = gate.refusal();
    let change = async |watch: &mut RefusalWatch| {
        timeout(60 * MINUTE, watch.changed()).await.unwrap();
    };
    let nothing = async |watch: &mut RefusalWatch, time| {
        assert!(timeout(time, watch.changed()).await.is_err());
    };
    assert_eq!(watch.left(), None);
    nothing(&mut watch, 60 * MINUTE).await;
    let late = gate.pass().await.ok().unwrap();
    hear(&gate, REFUSAL).await;
    change(&mut watch).await;
    assert_eq!(watch.left(), Some(delay(600_000)));
    late.heard(REFUSAL).await;
    nothing(&mut watch, 4 * MINUTE).await;
    assert_eq!(watch.left(), Some(delay(360_000)));
    let from = Instant::now();
    change(&mut watch).await;
    assert_eq!(from.elapsed().as_secs(), 360);
    assert_eq!(watch.left(), None);
    // Nor what the first request says, unless it is refused.
    hear(&gate, Heard::Nothing).await;
    hear(&gate, Heard::Answer).await;
    nothing(&mut watch, MINUTE).await;
    nothing(&mut RefusalWatch::never(), MINUTE).await;
}

/// A wait that cannot be written still counts.
#[tokio::test(start_paused = true)]
async fn a_lost_folder_does_not_open_the_gate() {
    let machine = Machine::new();
    let gate = machine.start();
    std::fs::remove_dir_all(machine.folder.path()).unwrap();
    hear(&gate, REFUSAL).await;
    assert!(gate.pass().await.is_err());
    assert_eq!(minutes_left(&gate), Some(10));
}

/// F565: what is left of a wait is never said to be nothing.
#[test]
fn minutes_are_rounded_up() {
    for (wait, expected) in [
        (Duration::from_nanos(1), 1),
        (MINUTE, 1),
        (MINUTE + Duration::from_millis(1), 2),
        (10 * MINUTE, 10),
    ] {
        assert_eq!(minutes(wait), expected, "{wait:?}");
    }
}
