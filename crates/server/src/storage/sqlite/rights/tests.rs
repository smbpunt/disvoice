//! The rights read from the database, and the writes that touch them.

use disvoice_protocol::{Nickname, PublicKey, Timestamp};

use super::*;
use crate::auth::login::UserWriter;
use crate::direct::Pair;
use crate::moderation::AdminKeys;
use crate::rights::Powers;
use crate::rights::fixtures::{Rank, powers};
use crate::storage::publication::tests::initialize;

fn key(n: u8) -> PublicKey {
    PublicKey::from_bytes([n; 32])
}

fn create(store: &mut SqliteStore, n: u8) -> UserId {
    let nickname = Nickname::new(format!("user{n}")).unwrap();
    let created = store.create_user(&key(n), &nickname, Timestamp(0));
    created.unwrap().id
}

/// The rights of now, read again after each change; an identity that the
/// database does not know has none, rather than those of everybody.
#[test]
fn the_rights_are_those_of_now_and_an_unknown_identity_has_none() {
    let mut store = SqliteStore::open_in_memory().unwrap();
    let alice = create(&mut store, 1);
    assert_eq!(store.powers_now(alice).unwrap(), powers(Rank::Visitor));
    store.add_admin_key(&key(1), Timestamp(1)).unwrap();
    assert_eq!(store.powers_now(alice).unwrap(), Powers::admin());
    store.remove_admin_key(&key(1)).unwrap();
    assert_eq!(store.powers_now(alice).unwrap(), powers(Rank::Visitor));

    let unknown = UserId::new(99).unwrap();
    assert!(matches!(
        store.powers_now(unknown),
        Err(StoreError::Corrupt(_))
    ));
    let viewer = store.viewer_now(unknown, None);
    assert!(matches!(viewer, Err(StoreError::Corrupt(_))));
}

/// The viewer carries the floor of the member and their invitation (F54,
/// F110).
#[test]
fn the_viewer_carries_its_floor_and_its_invitation() {
    let mut store = SqliteStore::open_in_memory().unwrap();
    let alice = create(&mut store, 1);
    let sql = "UPDATE users SET history_floor = 7";
    store.connection.execute(sql, []).unwrap();
    let invited = ChannelId::new(4).ok();
    let viewer = store.viewer_now(alice, invited).unwrap();
    let expected = Viewer {
        guest: invited,
        ..Viewer::new(powers(Rank::Visitor), HistoryFloor::new(7))
    };
    assert_eq!(viewer, expected);
}

/// The roles of everyone, connected or not. A conversation, kept with the
/// channels, is none of them, and touches no right.
#[test]
fn the_stored_rights_hold_everyone_and_no_conversation() {
    let mut store = SqliteStore::open_in_memory().unwrap();
    initialize(&mut store);
    let (alice, bob) = (create(&mut store, 1), create(&mut store, 2));
    store.add_admin_key(&key(2), Timestamp(1)).unwrap();
    assert_eq!(store.take_rights_touch(), RightsTouch::Touched);
    let pair = Pair::of(alice, bob).unwrap();
    store.open_direct(pair, alice, Timestamp(2)).unwrap();
    assert_eq!(store.take_rights_touch(), RightsTouch::Untouched);

    let stored = store.stored_rights().unwrap();
    let now = [alice, bob].map(|user| stored.roles.powers_of(user));
    assert_eq!(now, [Some(powers(Rank::Visitor)), Some(Powers::admin())]);
    assert_eq!(stored.channels.layout().channels, []);
}
