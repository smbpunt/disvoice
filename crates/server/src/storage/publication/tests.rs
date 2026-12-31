//! What is published, to whom and when, through the database thread.

use std::sync::{Mutex, PoisonError};

use crate::rights::Powers;
use crate::rights::fixtures::{Rank, powers};
use disvoice_protocol::{AdminToken, Nickname, PublicKey, ServerName, Timestamp, UserId};

use super::super::{Database, StoreError};
use super::*;
use crate::administration::SettingsWriter;
use crate::auth::login::UserWriter;
use crate::bootstrap::{BootstrapStore, InitialLayout, InitialSettings};
use crate::layout::{ChannelDraft, ChannelWriter};
use crate::moderation::AdminKeys;
use crate::provisioning::Atomic;
use crate::rights::channel_of;

/// A table, and who received it.
type Received = (&'static str, Arc<RightsTable>);

/// The tables received, in the order they arrived.
#[derive(Clone, Default)]
struct Log(Arc<Mutex<Vec<Received>>>);

struct Listener {
    name: &'static str,
    log: Log,
}

impl RightsFollower for Listener {
    fn follow(&self, table: Arc<RightsTable>) {
        let mut log = self.log.0.lock().unwrap_or_else(PoisonError::into_inner);
        log.push((self.name, table));
    }
}

impl Log {
    /// What arrived since the last time.
    fn take(&self) -> Vec<Received> {
        std::mem::take(&mut *self.0.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

/// Gives the server its settings, without channels nor members.
pub(in crate::storage) fn initialize(store: &mut SqliteStore) {
    let settings = InitialSettings {
        name: ServerName::new("test").unwrap(),
        password: None,
        admin_token: AdminToken::from_bytes([1; 16]),
        now: Timestamp(0),
    };
    let layout = InitialLayout::default();
    store.initialize(&settings, &layout).unwrap();
}

const NAMES: [&str; 3] = ["registry", "voice", "playback"];

/// A database followed by three, their first table already taken.
async fn followed() -> (Database, Log) {
    let database = Database::in_memory().unwrap();
    let log = follow(&database).await;
    (database, log)
}

/// Three follow this new database, their first table already taken.
async fn follow(database: &Database) -> Log {
    let log = Log::default();
    database.call(initialize).await.unwrap();
    let listener = |name| {
        let log = log.clone();
        Box::new(Listener { name, log }) as Box<dyn RightsFollower>
    };
    let followers = NAMES.map(listener).into_iter().collect();
    database.publish_rights_to(followers).await.unwrap();
    let first = log.take();
    let names: Vec<_> = first.iter().map(|(name, _)| *name).collect();
    assert_eq!(names, NAMES);
    log
}

fn key(n: u8) -> PublicKey {
    PublicKey::from_bytes([n; 32])
}

fn create(store: &mut SqliteStore, n: u8) -> Result<UserId, StoreError> {
    let nickname = Nickname::new(format!("user{n}")).unwrap();
    Ok(store.create_user(&key(n), &nickname, Timestamp(1))?.id)
}

fn draft() -> ChannelDraft {
    let model = channel_of(1);
    ChannelDraft {
        category_id: None,
        name: model.name,
        kind: model.kind,
        position: model.position,
        history: model.history,
        audience: model.audience,
        files: model.files,
        formatting: model.formatting,
        keep_files: model.keep_files,
        keep_messages: model.keep_messages,
    }
}

/// Each change goes to everyone in the same order, under a new number, before
/// whoever asked for it is answered; a first connection too.
#[tokio::test]
async fn each_change_reaches_everyone_in_order_before_the_answer() {
    let (database, log) = followed().await;
    let user = database.call(|store| create(store, 1)).await;
    let user = user.unwrap().unwrap();
    let created = log.take();
    database
        .call(|store| store.add_admin_key(&key(1), Timestamp(2)))
        .await
        .unwrap()
        .unwrap();
    let promoted = log.take();
    for (tables, role) in [(&created, Rank::Visitor), (&promoted, Rank::Admin)] {
        let names: Vec<_> = tables.iter().map(|(name, _)| *name).collect();
        assert_eq!(names, NAMES);
        assert!(
            tables
                .iter()
                .all(|(_, table)| table.powers_of(user) == Some(powers(role)))
        );
        assert!(
            tables
                .iter()
                .all(|(_, t)| t.revision() == tables[0].1.revision())
        );
    }
    assert!(created[0].1.revision() < promoted[0].1.revision());
}

/// A role and a channel written together arrive together: no table holds one
/// without the other.
#[tokio::test]
async fn a_transaction_gives_a_single_table() {
    let (database, log) = followed().await;
    let write = |store: &mut SqliteStore| {
        store.atomically(|store| {
            let user = create(store, 1)?;
            store.insert_channel(&draft())?;
            store.add_admin_key(&key(1), Timestamp(2))?;
            Ok::<_, StoreError>(user)
        })
    };
    let user = database.call(write).await.unwrap().unwrap();
    let tables = log.take();
    assert_eq!(tables.len(), NAMES.len());
    for (_, table) in tables {
        assert_eq!(table.powers_of(user), Some(Powers::admin()));
        assert_eq!(table.layout().channels.len(), 1);
    }
}

/// What failed was never written: nothing is published. Nor is what touches
/// no right.
#[tokio::test]
async fn neither_a_failure_nor_another_write_is_published() {
    let (database, log) = followed().await;
    let write = |store: &mut SqliteStore| {
        store.atomically(|store| {
            store.insert_channel(&draft())?;
            create(store, 1)?;
            Err::<(), _>(StoreError::Unavailable)
        })
    };
    assert!(database.call(write).await.unwrap().is_err());
    let name = ServerName::new("autre").unwrap();
    let renamed = database.call(move |store| store.set_server_name(&name));
    renamed.await.unwrap().unwrap();
    assert_eq!(log.take().len(), 0);
}

/// Rights written but unreadable: whoever changed them is not told that it is
/// done, a job that changes none is served, and they are published as soon as
/// they can be read, without waiting for another job.
#[tokio::test]
async fn rights_that_could_not_be_read_are_published_later() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("server.db");
    let database = Database::open(&path).unwrap();
    let log = follow(&database).await;
    let user = database.call(|store| create(store, 1)).await;
    let user = user.unwrap().unwrap();
    log.take();
    let file = rusqlite::Connection::open(&path).unwrap();
    let hide = "ALTER TABLE channels RENAME COLUMN name TO hidden";
    file.execute_batch(hide).unwrap();
    let promote = |store: &mut SqliteStore| store.add_admin_key(&key(1), Timestamp(2));
    assert!(database.call(promote).await.is_err());
    let now = database.call(move |store| store.powers_now(user)).await;
    assert_eq!(now.unwrap().unwrap(), Powers::admin());
    assert_eq!(log.take().len(), 0);

    let show = "ALTER TABLE channels RENAME COLUMN hidden TO name";
    file.execute_batch(show).unwrap();
    let published = async {
        loop {
            let tables = log.take();
            if !tables.is_empty() {
                return tables;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    };
    let tables = tokio::time::timeout(RETRY * 10, published).await.unwrap();
    assert_eq!(tables[0].1.powers_of(user), Some(Powers::admin()));
}
