//! The floors follow the rights in the same transaction, and are read back as
//! they were. Each cause against a real server: `tests/access_causes.rs`.

use disvoice_protocol::{
    BanExpiry, HistoryMode, MessageBody, Nickname, PublicKey, RoleId, Timestamp,
};

use super::super::RightsTouch;
use super::*;
use crate::auth::login::{LoginRequest, UserWriter, login};
use crate::channel_settings::OwnSettings;
use crate::channel_settings::fixtures::{full_draft, open, reserved};
use crate::chat::{ChannelLookup, MessageDraft, MessageWriter};
use crate::layout::{ChannelWriter, DefaultsWriter};
use crate::moderation::{AdminKeys, BanRecord, BanWriter};
use crate::rights::fixtures::MEMBER;
use crate::storage::publication::tests::initialize;

fn key(n: u8) -> PublicKey {
    PublicKey::from_bytes([n; 32])
}

fn create(store: &mut SqliteStore, n: u8) -> UserId {
    let nickname = Nickname::new(format!("user{n}")).unwrap();
    let created = store.create_user(&key(n), &nickname, Timestamp(0));
    created.unwrap().id
}

/// Says something there; its identifier, what the floor of an access gained
/// right after is.
fn say(store: &mut SqliteStore, channel_id: ChannelId, author_id: UserId) -> u64 {
    let draft = MessageDraft {
        channel_id,
        author_id,
        body: Some(MessageBody::new("bonjour").unwrap()),
        created_at: Timestamp(0),
        reply_to: None,
    };
    store.insert_message(&draft).unwrap().get()
}

fn floor(store: &SqliteStore, channel: ChannelId, user: UserId) -> Option<u64> {
    let floor = store.read_since(channel, user).unwrap();
    // What is kept in memory is what the database holds.
    assert_eq!(*store.access, load(&store.connection).unwrap());
    floor.map(HistoryFloor::get)
}

fn member() -> RoleId {
    RoleId::new(MEMBER).unwrap()
}

/// A server where only the members see `salon`, with an admin and bob, who has
/// no role; and a message there.
fn server() -> (SqliteStore, UserId, UserId, ChannelId) {
    let mut store = SqliteStore::open_in_memory().unwrap();
    initialize(&mut store);
    store.add_admin_key(&key(1), Timestamp(0)).unwrap();
    let (root, bob) = (create(&mut store, 1), create(&mut store, 2));
    let salon = store.insert_channel(&full_draft("salon", OwnSettings::default()));
    let salon = salon.unwrap();
    say(&mut store, salon, root);
    (store, root, bob, salon)
}

/// Gained at the last message, lost, then gained again from the return; a role
/// more, or one less that does not give the channel, changes nothing. The
/// channel is read in full: the row is the same.
#[test]
fn an_access_lost_then_found_again_starts_again() {
    let (mut store, root, bob, salon) = server();
    assert_eq!(floor(&store, salon, root), Some(0));
    assert_eq!(floor(&store, salon, bob), None);
    store.add_holder(&key(2), member(), Timestamp(1)).unwrap();
    assert_eq!(floor(&store, salon, bob), Some(1));
    say(&mut store, salon, root);
    store.add_admin_key(&key(2), Timestamp(2)).unwrap();
    store.remove_holder(&key(2), member()).unwrap();
    assert_eq!(floor(&store, salon, bob), Some(1), "another role");
    store.remove_admin_key(&key(2)).unwrap();
    assert_eq!(floor(&store, salon, bob), None);
    store.add_holder(&key(2), member(), Timestamp(3)).unwrap();
    assert_eq!(floor(&store, salon, bob), Some(2));
    assert_eq!(floor(&store, salon, root), Some(0));
}

/// What is lost and found again in one transaction was never lost; one that
/// fails leaves the floors, and does not publish any.
#[test]
fn the_floors_change_with_their_transaction_or_not_at_all() {
    let (mut store, root, bob, salon) = server();
    store.add_holder(&key(2), member(), Timestamp(1)).unwrap();
    say(&mut store, salon, root);
    let moved = store.atomically(|store| {
        store.remove_holder(&key(2), member())?;
        store.add_holder(&key(2), member(), Timestamp(2))
    });
    moved.unwrap();
    assert_eq!(floor(&store, salon, bob), Some(1));
    store.take_rights_touch();
    let before = store.stored_rights().unwrap();
    let failed: Result<(), StoreError> = store.atomically(|store| {
        store.remove_holder(&key(2), member())?;
        store.save_defaults(&open())?;
        // Everything is compared, then fails.
        store.reconcile_access()?;
        Err(StoreError::Corrupt("failed".into()))
    });
    assert!(failed.is_err());
    assert_eq!(floor(&store, salon, bob), Some(1));
    assert_eq!(store.take_rights_touch(), RightsTouch::Untouched);
    assert_eq!(store.stored_rights().unwrap(), before);
}

/// The published rights hold the floors that go with them.
#[test]
fn the_floors_are_published_with_the_rights() {
    let (mut store, _, bob, salon) = server();
    store.add_holder(&key(2), member(), Timestamp(1)).unwrap();
    let stored = store.stored_rights().unwrap();
    let since = stored.access.since(salon, bob);
    assert_eq!(since, Some(HistoryFloor::new(1)));
    assert!(stored.roles.holds(bob, member()));
}

/// A channel created is read from its creation; deleted, it leaves no floor.
#[test]
fn a_channel_comes_and_goes_with_its_floors() {
    let (mut store, root, bob, salon) = server();
    store.save_defaults(&open()).unwrap();
    assert_eq!(floor(&store, salon, bob), Some(1));
    let hidden = store.insert_channel(&full_draft("admins", reserved()));
    let hidden = hidden.unwrap();
    assert_eq!(floor(&store, hidden, root), Some(1));
    assert_eq!(floor(&store, hidden, bob), None);
    store.delete_channel(salon).unwrap();
    assert_eq!(floor(&store, salon, bob), None);
    assert_eq!(floor(&store, salon, root), None);
}

/// A ban in progress takes the accesses away; at its end nothing moves before
/// the return of the person, counted once, or before it is lifted.
#[test]
fn a_ban_ends_with_the_return_of_the_person() {
    let (mut store, root, bob, salon) = server();
    store.save_defaults(&open()).unwrap();
    let ban = |at: i64| BanRecord {
        public_key: key(2),
        banned_by: Some(root),
        created_at: Timestamp(0),
        expiry: BanExpiry::Until { at: Timestamp(at) },
    };
    store.record_ban(&ban(10)).unwrap();
    assert_eq!(floor(&store, salon, bob), None);
    say(&mut store, salon, root);
    store.end_ban(&key(2)).unwrap();
    assert_eq!(floor(&store, salon, bob), Some(2));
    say(&mut store, salon, root);
    store.end_ban(&key(2)).unwrap();
    assert!(store.remove_ban(&key(2)).unwrap());
    assert_eq!(floor(&store, salon, bob), Some(2), "already back");
    store.record_ban(&ban(10)).unwrap();
    assert!(store.remove_ban(&key(2)).unwrap());
    assert_eq!(floor(&store, salon, bob), Some(3), "lifted");
    // Already over when written, from a file: nobody loses anything.
    store.record_ban(&ban(0)).unwrap();
    assert_eq!(floor(&store, salon, bob), Some(3));
}

/// A role given to an identity that never came gives no access before its
/// first connection.
#[test]
fn whoever_never_came_reads_from_their_first_connection() {
    let (mut store, root, _, salon) = server();
    store.add_holder(&key(3), member(), Timestamp(1)).unwrap();
    say(&mut store, salon, root);
    let carol = create(&mut store, 3);
    assert_eq!(floor(&store, salon, carol), Some(2));
}

/// Banned before they ever came, they read from their first visit once the ban
/// is over.
#[test]
fn a_ban_before_the_first_visit_ends_with_it() {
    let (mut store, root, _, salon) = server();
    store.save_defaults(&open()).unwrap();
    let ban = BanRecord {
        public_key: key(3),
        banned_by: Some(root),
        created_at: Timestamp(0),
        expiry: BanExpiry::Until { at: Timestamp(10) },
    };
    store.record_ban(&ban).unwrap();
    let visit = LoginRequest {
        public_key: key(3),
        nickname: Nickname::new("carol").unwrap(),
        now: Timestamp(20),
    };
    let carol = login(&mut store, &visit).unwrap().user_id;
    assert_eq!(floor(&store, salon, carol), Some(1));
}

/// Closed and opened again, the database gives the same floors.
#[test]
fn the_floors_stay_across_a_restart() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("base.sqlite");
    let mut store = SqliteStore::open(&path, Timestamp(0)).unwrap();
    store.add_admin_key(&key(1), Timestamp(0)).unwrap();
    let root = create(&mut store, 1);
    let mut draft = full_draft("salon", OwnSettings::default());
    draft.own.history = crate::channel_settings::Inherited::Own(HistoryMode::SinceJoin);
    let salon = store.insert_channel(&draft).unwrap();
    say(&mut store, salon, root);
    let before = Accesses::clone(&store.access);
    drop(store);
    let store = SqliteStore::open(&path, Timestamp(0)).unwrap();
    assert_eq!(floor(&store, salon, root), Some(0));
    assert_eq!(*store.access, before);
}
