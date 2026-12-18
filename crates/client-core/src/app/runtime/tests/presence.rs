//! Status end to end (F284 to F290), from the application, against a real
//! server, the system idle time given by a test source: the automatic
//! "Away" seen by the others and cancelled by the activity, the locked
//! screen, voice, "Invisible", two servers, and the readings that stop.
//! The status of `auth` is in `presence_auth`.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use disvoice_protocol::Status;
use disvoice_server::RunningServer;

use super::{Client, channel, server, shown};
use crate::app::intent::{Intent, ProfileIntent};
use crate::app::view::AppView;
use crate::presence::{FakeIdle, IdleReading, IdleSource, SessionState};

/// Idle for `seconds`, screen in `session`.
pub(super) fn reading(seconds: u64, session: SessionState) -> IdleReading {
    IdleReading::Available {
        idle: Duration::from_secs(seconds),
        session,
    }
}

/// Just active.
pub(super) fn active() -> IdleReading {
    reading(0, SessionState::Active)
}

/// Status of `name` in the members column of the displayed server; `None`
/// if absent.
pub(super) fn status_of(view: &AppView, name: &str) -> Option<Status> {
    shown(view)?
        .members
        .members
        .iter()
        .find(|member| member.name == name)
        .map(|member| member.status)
}

pub(super) fn choose(client: &Client, status: Status) {
    client.send(Intent::Profile(ProfileIntent::ChooseStatus(status)));
}

/// Alice, read on `idle`, and Bob, both on `server`; Bob sees Alice
/// online.
pub(super) async fn alice_and_bob(
    server: &RunningServer,
    idle: impl IdleSource + 'static,
) -> (Client, Client) {
    let mut alice = Client::launch_idle(idle).await;
    let mut bob = Client::launch().await;
    alice.add_server(server, "alice").await;
    bob.add_server(server, "bob").await;
    bob.wait("alice online", |view| {
        status_of(view, "alice") == Some(Status::Online)
    })
    .await;
    (alice, bob)
}

/// Source that counts its readings.
struct Counted {
    inner: FakeIdle,
    reads: Arc<AtomicUsize>,
}

impl IdleSource for Counted {
    fn supported(&self) -> bool {
        self.inner.supported()
    }

    fn read(&self) -> IdleReading {
        self.reads.fetch_add(1, Ordering::SeqCst);
        self.inner.read()
    }
}

/// The readings made by a [`Counted`] source.
struct Reads(Arc<AtomicUsize>);

impl Reads {
    /// `idle`, counted.
    fn count(idle: &FakeIdle) -> (Counted, Self) {
        let reads = Arc::new(AtomicUsize::new(0));
        let source = Counted {
            inner: idle.clone(),
            reads: Arc::clone(&reads),
        };
        (source, Self(reads))
    }

    /// Waits for `more` readings from now. A reading only starts once the
    /// engine has handled the one before: after two, what the source said
    /// when this was called has reached the model.
    async fn after(&self, more: usize) {
        let target = self.0.load(Ordering::SeqCst) + more;
        let waiting = async {
            while self.0.load(Ordering::SeqCst) < target {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        };
        tokio::time::timeout(super::WAIT, waiting)
            .await
            .expect("idle readings");
    }

    /// Readings made during `wait`, whatever is under way: to check that
    /// they stopped (a slow machine can only read less).
    async fn during(&self, wait: Duration) -> usize {
        let before = self.0.load(Ordering::SeqCst);
        tokio::time::sleep(wait).await;
        self.0.load(Ordering::SeqCst) - before
    }
}

/// Twenty periods of the engine tests.
const QUIET: Duration = Duration::from_millis(400);

/// F288: idle 15 minutes, the others see "Away"; active again, "Online".
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn fifteen_idle_minutes_turn_away_then_activity_online() {
    let data = tempfile::tempdir().expect("temporary folder");
    let server = server(data.path()).await;
    let idle = FakeIdle::new(active());
    let (source, reads) = Reads::count(&idle);
    let (mut alice, mut bob) = alice_and_bob(&server, source).await;

    idle.set(reading(14 * 60 + 59, SessionState::Active));
    reads.after(2).await;
    assert_eq!(
        status_of(&alice.views.borrow(), "alice"),
        Some(Status::Online)
    );
    idle.set(reading(15 * 60, SessionState::Active));
    bob.wait("alice away", |view| {
        status_of(view, "alice") == Some(Status::Away)
    })
    .await;
    alice
        .wait("alice sees herself away", |view| {
            status_of(view, "alice") == Some(Status::Away)
        })
        .await;
    idle.set(active());
    bob.wait("alice back online", |view| {
        status_of(view, "alice") == Some(Status::Online)
    })
    .await;

    alice.shutdown().await;
    bob.shutdown().await;
    server.shutdown().await;
}

/// F289: a locked screen turns "Away" at the next reading, without the
/// delay.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_locked_screen_turns_away_at_the_next_reading() {
    let data = tempfile::tempdir().expect("temporary folder");
    let server = server(data.path()).await;
    let idle = FakeIdle::new(active());
    let (alice, mut bob) = alice_and_bob(&server, idle.clone()).await;

    idle.set(reading(1, SessionState::Locked));
    bob.wait("alice away", |view| {
        status_of(view, "alice") == Some(Status::Away)
    })
    .await;

    alice.shutdown().await;
    bob.shutdown().await;
    server.shutdown().await;
}

/// F290, and the timer: in voice, a locked screen changes nothing and the
/// system is not read; "Do not disturb" chosen, not read either; back
/// "Online" out of voice, the readings start again and "Away" comes.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn in_voice_nothing_changes_and_the_readings_stop() {
    let data = tempfile::tempdir().expect("temporary folder");
    let server = server(data.path()).await;
    let idle = FakeIdle::new(active());
    let (source, reads) = Reads::count(&idle);
    let (mut alice, mut bob) = alice_and_bob(&server, source).await;
    reads.after(1).await;

    let salon = alice
        .wait("salon", |view| channel(view, "salon").is_some())
        .await;
    let salon = channel(&salon, "salon").map(|item| item.id).expect("salon");
    alice.send(Intent::JoinVoice(salon));
    alice.wait("in voice", |view| view.voice.is_some()).await;
    idle.set(reading(3_600, SessionState::Locked));
    // At most one reading started before joining.
    assert!(reads.during(QUIET).await <= 1);
    assert_eq!(
        status_of(&bob.views.borrow(), "alice"),
        Some(Status::Online)
    );

    alice.send(Intent::LeaveVoice);
    choose(&alice, Status::DoNotDisturb);
    bob.wait("alice in do not disturb", |view| {
        status_of(view, "alice") == Some(Status::DoNotDisturb)
    })
    .await;
    assert!(reads.during(QUIET).await <= 1);

    choose(&alice, Status::Online);
    bob.wait("alice away once back online", |view| {
        status_of(view, "alice") == Some(Status::Away)
    })
    .await;

    alice.shutdown().await;
    bob.shutdown().await;
    server.shutdown().await;
}

/// F286: Alice Invisible is absent from Bob's list; she sees herself
/// "Invisible"; back "Online", Bob sees her again.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_invisible_member_is_absent_from_the_list_of_another() {
    let data = tempfile::tempdir().expect("temporary folder");
    let server = server(data.path()).await;
    let (mut alice, mut bob) = alice_and_bob(&server, FakeIdle::new(active())).await;

    choose(&alice, Status::Invisible);
    bob.wait("alice gone", |view| status_of(view, "alice").is_none())
        .await;
    alice
        .wait("alice sees herself invisible", |view| {
            status_of(view, "alice") == Some(Status::Invisible)
        })
        .await;
    choose(&alice, Status::Online);
    bob.wait("alice back", |view| {
        status_of(view, "alice") == Some(Status::Online)
    })
    .await;

    alice.shutdown().await;
    bob.shutdown().await;
    server.shutdown().await;
}

/// F284, S1: the chosen status reaches both servers of Alice.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_chosen_status_reaches_two_servers() {
    let (one_data, two_data) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let one = server(one_data.path()).await;
    let two = server(two_data.path()).await;
    let (mut alice, mut bob) = alice_and_bob(&one, FakeIdle::new(active())).await;
    let mut carol = Client::launch().await;
    alice.add_server(&two, "alice").await;
    carol.add_server(&two, "carol").await;
    carol
        .wait("alice online on two", |view| {
            status_of(view, "alice") == Some(Status::Online)
        })
        .await;

    choose(&alice, Status::DoNotDisturb);
    for (who, client) in [("bob", &mut bob), ("carol", &mut carol)] {
        client
            .wait(&format!("{who} sees alice in do not disturb"), |view| {
                status_of(view, "alice") == Some(Status::DoNotDisturb)
            })
            .await;
    }

    for client in [alice, bob, carol] {
        client.shutdown().await;
    }
    one.shutdown().await;
    two.shutdown().await;
}
