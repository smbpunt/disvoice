//! F586: the dates follow the registry, which never waits for them.

use std::sync::Arc;
use std::sync::mpsc as blocking;
use std::time::Duration;

use crate::rights::fixtures::{Rank, standing_of};
use disvoice_protocol::{Nickname, OnlineUser, PublicKey, ServerMessage, Status};
use tempfile::TempDir;

use super::*;
use crate::config::MaxUsers;
use crate::hub::{self, HubHandle, OnlineSession};
use crate::rights::{HistoryFloor, table_of};
use crate::server_info::Layout;
use crate::storage::memory::MemoryStore;
use crate::{Clock, ManualClock};

const PATIENCE: Duration = Duration::from_secs(5);
const START: i64 = 1_000_000;
const FILE: &str = "base.sqlite";

/// A registry whose sightings are written, and its members 1 to `count`,
/// never connected.
struct World {
    folder: TempDir,
    database: Database,
    clock: Arc<ManualClock>,
    hub: HubHandle,
    task: LastSeenTask,
    users: Vec<UserId>,
}

impl World {
    async fn new(count: u8) -> Self {
        let folder = tempfile::tempdir().unwrap();
        let database = Database::open(&folder.path().join(FILE)).unwrap();
        let create = move |store: &mut crate::storage::SqliteStore| -> Vec<UserId> {
            let create = |n: u8| {
                let nickname = Nickname::new(format!("user{n}")).unwrap();
                let key = PublicKey::from_bytes([n; 32]);
                store.create_user(&key, &nickname, Timestamp(1)).unwrap().id
            };
            (1..=count).map(create).collect()
        };
        let users = database.call(create).await.unwrap();
        let clock = Arc::new(ManualClock::new(Timestamp(START)));
        let shared: Arc<dyn Clock> = clock.clone();
        let (hub, sightings) = hub::spawn(shared);
        let members: Vec<_> = users.iter().map(|id| (id.get(), Rank::Member)).collect();
        hub.follow(table_of(1, &members, Layout::default())).await;
        let task = LastSeenTask::spawn(database.clone(), hub.clone(), sightings);
        Self {
            folder,
            database,
            clock,
            hub,
            task,
            users,
        }
    }

    async fn join(&self, user_id: UserId, status: Status) -> (u64, mpsc::Receiver<ServerMessage>) {
        let user = OnlineUser {
            user_id,
            nickname: Nickname::new(format!("user{user_id}")).unwrap(),
            standing: standing_of(Rank::Member),
            status,
            avatar: None,
        };
        let session = OnlineSession::new(user, HistoryFloor::default());
        let (outbox, inbox) = mpsc::channel(64);
        let joined = self.hub.join(session, outbox, MaxUsers::DEFAULT);
        (joined.await.unwrap().unwrap().serial, inbox)
    }

    /// Stops as the server does; the date of each member.
    async fn stop(self) -> Vec<Option<i64>> {
        self.hub.shutdown().await.unwrap();
        self.task.finish().await;
        let read = |store: &mut crate::storage::SqliteStore| store.last_seen_dates();
        self.database.call(read).await.unwrap()
    }
}

/// While the database is stuck, the registry goes on; then the last passage
/// of each member wins, whatever their number.
#[tokio::test]
async fn the_registry_does_not_wait_and_the_last_passage_wins() {
    let world = World::new(2).await;
    let (stuck, release) = blocking::channel::<()>();
    let database = world.database.clone();
    let holding = tokio::spawn(async move { database.call(move |_| release.recv()).await });
    let (first, second) = (world.users[0], world.users[1]);
    let going_on = async {
        for _ in 0..300 {
            let (serial, _inbox) = world.join(first, Status::Online).await;
            world.clock.advance_seconds(1);
            let turned = world.hub.set_status(first, serial, Status::Invisible);
            turned.await.unwrap();
            // Handled, so dated, before the clock goes on.
            world.hub.sessions().await.unwrap();
            world.clock.advance_seconds(1);
            world.hub.leave(first, serial).await.unwrap();
        }
        let (serial, inbox) = world.join(second, Status::Away).await;
        assert_eq!(world.hub.sessions().await.unwrap().len(), 1);
        (serial, inbox)
    };
    let (_, _inbox) = tokio::time::timeout(PATIENCE, going_on).await.unwrap();
    world.clock.advance_seconds(60);
    stuck.send(()).unwrap();
    holding.await.unwrap().unwrap().unwrap();
    let turned_invisible = START + 599_000;
    let stopped = START + 660_000;
    assert_eq!(world.stop().await, [Some(turned_invisible), Some(stopped)]);
}

/// The stop writes in one go the date of everyone shown, and ends the task
/// although the registry is still there.
#[tokio::test]
async fn the_stop_dates_the_sessions_still_shown() {
    let world = World::new(3).await;
    let mut inboxes = Vec::new();
    let statuses = [Status::Online, Status::Invisible, Status::DoNotDisturb];
    for (user, status) in world.users.iter().zip(statuses) {
        inboxes.push(world.join(*user, status).await);
    }
    world.clock.advance_seconds(3_600);
    let hub = world.hub.clone();
    let stopped = tokio::time::timeout(PATIENCE, world.stop()).await.unwrap();
    let at = Some(START + 3_600_000);
    assert_eq!(stopped, [at, Some(1), at]);
    assert!(hub.sessions().await.unwrap().is_empty());
}

/// Dates the database refuses are written later: with those of the next
/// passage, or at the stop.
#[tokio::test]
async fn a_date_refused_by_the_database_is_written_later() {
    for next_passage in [false, true] {
        let world = World::new(2).await;
        let (first, second) = (world.users[0], world.users[1]);
        let file = rusqlite::Connection::open(world.folder.path().join(FILE)).unwrap();
        let broken = "CREATE TRIGGER broken BEFORE UPDATE OF last_seen_at ON users
                      BEGIN SELECT RAISE(ABORT, 'broken'); END";
        file.execute_batch(broken).unwrap();
        let (serial, _inbox) = world.join(first, Status::Online).await;
        world.hub.leave(first, serial).await.unwrap();
        // Time for the refusal.
        tokio::time::sleep(Duration::from_millis(100)).await;
        file.execute_batch("DROP TRIGGER broken").unwrap();
        world.clock.advance_seconds(1);
        if next_passage {
            let (serial, _inbox) = world.join(second, Status::Online).await;
            world.hub.leave(second, serial).await.unwrap();
        }
        let other = if next_passage { START + 1_000 } else { 1 };
        assert_eq!(world.stop().await, [Some(START), Some(other)]);
    }
}

/// Does `inbox` hold the announcement, now or after a wait?
async fn announced(inbox: &mut mpsc::Receiver<ServerMessage>) -> bool {
    let changed = ServerMessage::Members(disvoice_protocol::MemberEvent::MembersChanged);
    let waiting = async {
        while let Some(message) = inbox.recv().await {
            if message == changed {
                return true;
            }
        }
        false
    };
    let waited = tokio::time::timeout(Duration::from_millis(300), waiting).await;
    waited.unwrap_or(false)
}

/// F584: the admins are told once the date can be read, so not while the
/// database refuses it; the next writing tells it, whatever it writes.
#[tokio::test]
async fn the_admins_are_told_once_the_date_is_written() {
    let world = World::new(3).await;
    let [admin, first, second] = world.users[..] else {
        unreachable!()
    };
    let (_, mut inbox) = world.join(admin, Status::Online).await;
    let roles = [
        (admin.get(), Rank::Admin),
        (first.get(), Rank::Member),
        (second.get(), Rank::Member),
    ];
    world
        .hub
        .follow(table_of(2, &roles, Layout::default()))
        .await;
    let file = rusqlite::Connection::open(world.folder.path().join(FILE)).unwrap();
    let broken = "CREATE TRIGGER broken BEFORE UPDATE OF last_seen_at ON users
                  BEGIN SELECT RAISE(ABORT, 'broken'); END";
    file.execute_batch(broken).unwrap();
    let (serial, _first) = world.join(first, Status::Online).await;
    world.hub.leave(first, serial).await.unwrap();
    assert!(!announced(&mut inbox).await, "not written");
    file.execute_batch("DROP TRIGGER broken").unwrap();
    // An arrival alone: it makes nobody offline, but the first one waits.
    let (serial, _second) = world.join(second, Status::Online).await;
    assert!(announced(&mut inbox).await, "written with the arrival");
    assert!(!announced(&mut inbox).await, "told once");
    world.hub.leave(second, serial).await.unwrap();
    assert!(announced(&mut inbox).await);
    world.stop().await;
}

fn sightings(at: i64, users: &[u64]) -> Sightings {
    let seen = users.iter().map(|id| Sighting {
        user_id: UserId::new(*id).unwrap(),
        nickname: Nickname::new("bob").unwrap(),
        passage: Passage::Departure,
    });
    Sightings {
        at: Timestamp(at),
        seen: seen.collect(),
        offline: OfflineMembers::Joined,
    }
}

/// The order of the passages decides, not the clock: set back, it still
/// gives the last date.
#[test]
fn the_last_sighting_of_a_member_is_written() {
    let mut store = MemoryStore::default();
    let batch = [
        sightings(5, &[1, 2]),
        sightings(9, &[1]),
        sightings(7, &[1]),
    ];
    write(&mut store, &dates_of(&batch).collect()).unwrap();
    let last_seen = |id| store.last_seen(UserId::new(id).unwrap());
    assert_eq!(last_seen(1), Some(Timestamp(7)));
    assert_eq!(last_seen(2), Some(Timestamp(5)));
}
