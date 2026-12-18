//! Same scenarios in memory and in SQLite: roles by key, last admin,
//! bans by key, unban, stable order of the lists.

use super::*;
use crate::auth::login::{
    BanLookup, LoginError, LoginRequest, RoleLookup, UserLookup, UserWriter, login,
};
use crate::profile::MemberCounter;
use crate::provisioning::Atomic;
use crate::storage::SqliteStore;
use crate::storage::memory::MemoryStore;
use disvoice_protocol::{BanDuration, BanSeconds, Nickname};

trait Store:
    UserDirectory
    + AdminKeys
    + BanWriter
    + BanList
    + BanLookup
    + RoleLookup
    + UserLookup
    + UserWriter
    + MuteStore
    + MemberCounter
    + Atomic
{
}
impl<S> Store for S where
    S: UserDirectory
        + MuteStore
        + AdminKeys
        + BanWriter
        + BanList
        + BanLookup
        + RoleLookup
        + UserLookup
        + UserWriter
        + MemberCounter
        + Atomic
{
}

fn key(byte: u8) -> PublicKey {
    PublicKey::from_bytes([byte; 32])
}

fn create<S: Store>(store: &mut S, byte: u8, nickname: &str) -> UserId {
    store
        .create_user(&key(byte), &Nickname::new(nickname).unwrap(), Timestamp(0))
        .unwrap()
        .id
}

fn connect<S: Store>(store: &mut S, byte: u8, nickname: &str) -> Result<Role, LoginError> {
    let request = LoginRequest {
        public_key: key(byte),
        nickname: Nickname::new(nickname).unwrap(),
        now: Timestamp(0),
    };
    login(store, &request).map(|logged| logged.role)
}

/// Promotion, demotion, last admin not demotable.
fn roles<S: Store>(mut store: S) {
    let alice = create(&mut store, 1, "alice");
    let bob = create(&mut store, 2, "bob");
    set_role(&mut store, alice, Role::Admin, Timestamp(0)).unwrap();
    set_role(&mut store, alice, Role::Admin, Timestamp(1)).unwrap();
    assert_eq!(store.admin_keys().unwrap(), [key(1)]);
    assert_eq!(store.role_of_key(&key(1)).unwrap(), Role::Admin);
    assert!(matches!(
        set_role(&mut store, alice, Role::Member, Timestamp(0)),
        Err(ModerationError::LastAdmin)
    ));
    // Demoting a member removes no admin.
    set_role(&mut store, bob, Role::Member, Timestamp(0)).unwrap();
    set_role(&mut store, bob, Role::Admin, Timestamp(0)).unwrap();
    set_role(&mut store, alice, Role::Member, Timestamp(0)).unwrap();
    assert_eq!(store.admin_keys().unwrap(), [key(2)]);
    assert_eq!(store.role_of_key(&key(1)).unwrap(), Role::Member);
    let unknown = UserId::new(99).unwrap();
    assert!(matches!(
        set_role(&mut store, unknown, Role::Admin, Timestamp(0)),
        Err(ModerationError::NotFound)
    ));
}

/// A key declared admin before its first connection is admin from its
/// arrival; the list is returned in byte order.
fn admin_declared_before_first_login<S: Store>(mut store: S) {
    store.add_admin_key(&key(9), Timestamp(0)).unwrap();
    store.add_admin_key(&key(3), Timestamp(0)).unwrap();
    store.add_admin_key(&key(9), Timestamp(5)).unwrap();
    assert_eq!(store.admin_keys().unwrap(), [key(3), key(9)]);
    assert_eq!(connect(&mut store, 9, "mcp").unwrap(), Role::Admin);
    assert_eq!(connect(&mut store, 4, "membre").unwrap(), Role::Member);
}

/// Ban of a known user, of a never-seen key, then lifted.
fn bans<S: Store>(mut store: S) {
    let alice = create(&mut store, 1, "alice");
    let admin = create(&mut store, 2, "chef");
    let unknown = UserId::new(99).unwrap();
    let seconds = BanSeconds::new(60).unwrap();
    let temporary = BanDuration::Temporary { seconds }.expiry_from(Timestamp(0));
    let mut terms = BanTerms {
        banned_by: admin,
        created_at: Timestamp(0),
        expiry: temporary,
    };
    ban(&mut store, alice, terms).unwrap();
    assert_eq!(store.ban_of(&key(1)).unwrap(), Some(temporary));
    terms.expiry = BanExpiry::Permanent;
    ban(&mut store, alice, terms).unwrap();
    assert_eq!(store.ban_of(&key(1)).unwrap(), Some(BanExpiry::Permanent));
    assert!(matches!(
        ban(&mut store, unknown, terms),
        Err(ModerationError::NotFound)
    ));

    // Never-seen key: banned without user, refused at its first visit.
    let stranger = BanRecord {
        public_key: key(0),
        banned_by: None,
        created_at: Timestamp(0),
        expiry: BanExpiry::Permanent,
    };
    store.record_ban(&stranger).unwrap();
    assert!(matches!(
        connect(&mut store, 0, "inconnu"),
        Err(LoginError::Banned(BanExpiry::Permanent))
    ));
    assert_eq!(store.user_by_key(&key(0)).unwrap(), None);
    let listed: Vec<PublicKey> = store
        .bans()
        .unwrap()
        .iter()
        .map(|ban| ban.public_key)
        .collect();
    assert_eq!(listed, [key(0), key(1)]);

    unban(&mut store, &key(0)).unwrap();
    assert_eq!(connect(&mut store, 0, "inconnu").unwrap(), Role::Member);
    assert!(matches!(
        unban(&mut store, &key(0)),
        Err(ModerationError::NotFound)
    ));
    assert_eq!(
        store.bans().unwrap(),
        [KeyBan {
            public_key: key(1),
            expiry: BanExpiry::Permanent
        }]
    );
}

#[test]
fn roles_in_memory() {
    roles(MemoryStore::default());
}

#[test]
fn roles_in_sqlite() {
    roles(SqliteStore::open_in_memory().unwrap());
}

#[test]
fn admin_declared_before_first_login_in_memory() {
    admin_declared_before_first_login(MemoryStore::default());
}

#[test]
fn admin_declared_before_first_login_in_sqlite() {
    admin_declared_before_first_login(SqliteStore::open_in_memory().unwrap());
}

#[test]
fn bans_in_memory() {
    bans(MemoryStore::default());
}

#[test]
fn bans_in_sqlite() {
    bans(SqliteStore::open_in_memory().unwrap());
}

#[test]
fn only_the_sole_admin_is_the_last_one() {
    assert!(removes_last_admin(&[key(1)], &key(1)));
    assert!(!removes_last_admin(&[key(1)], &key(2)));
    assert!(!removes_last_admin(&[key(1), key(2)], &key(1)));
    // A server without admin (token not used yet) stays modifiable.
    assert!(!removes_last_admin(&[], &key(1)));
}

/// F108, F109: the mute is kept by key, lifted by an admin
/// only; an unknown user is not found.
fn mutes<S: Store>(mut store: S) {
    let alice = create(&mut store, 1, "alice");
    let bob = create(&mut store, 2, "bob");
    server_mute(&mut store, bob, ServerMute::Muted, Timestamp(5)).unwrap();
    server_mute(&mut store, bob, ServerMute::Muted, Timestamp(6)).unwrap();
    server_mute(&mut store, alice, ServerMute::Unmuted, Timestamp(6)).unwrap();
    assert_eq!(store.muted_users().unwrap(), [bob]);
    server_mute(&mut store, alice, ServerMute::Muted, Timestamp(7)).unwrap();
    server_mute(&mut store, bob, ServerMute::Unmuted, Timestamp(8)).unwrap();
    assert_eq!(store.muted_users().unwrap(), [alice]);
    let unknown = UserId::new(99).unwrap();
    assert!(matches!(
        server_mute(&mut store, unknown, ServerMute::Muted, Timestamp(9)),
        Err(ModerationError::NotFound)
    ));
}

#[test]
fn mutes_in_memory() {
    mutes(MemoryStore::default());
}

#[test]
fn mutes_in_sqlite() {
    mutes(SqliteStore::open_in_memory().unwrap());
}
