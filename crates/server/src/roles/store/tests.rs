//! The roles changed and given, each judged with its write.

use disvoice_protocol::{
    ErrorCode, Nickname, Position, PublicKey, RightState, RoleColor, RoleId, RoleName, ServerRight,
};

use super::*;
use crate::auth::login::UserWriter;
use crate::rights::fixtures::{ADMIN, EVERYONE, MEMBER, VISITOR, id};
use crate::roles::NewRole;

fn key(n: u8) -> PublicKey {
    PublicKey::from_bytes([n; 32])
}

fn create(store: &mut SqliteStore, n: u8) -> UserId {
    let nickname = Nickname::new(format!("user{n}")).unwrap();
    let created = store.create_user(&key(n), &nickname, Timestamp(0));
    created.unwrap().id
}

/// A server with an admin.
fn server() -> (SqliteStore, UserId) {
    let mut store = SqliteStore::open_in_memory().unwrap();
    let root = create(&mut store, 1);
    store.add_admin_key(&key(1), Timestamp(0)).unwrap();
    (store, root)
}

/// Creates a role that gives these rights by itself.
fn role(store: &mut SqliteStore, name: &str, parent: RoleId, rights: &[ServerRight]) -> RoleId {
    let admin = root(store);
    let new = NewRole {
        name: RoleName::new(name).unwrap(),
        color: RoleColor::Blue,
        parent,
    };
    edit(store, admin, RoleEdit::Create(new), None).unwrap();
    let roles = store.roles_now().unwrap();
    let created = roles.list().iter().map(|role| role.id).max().unwrap();
    for right in rights {
        let given = RoleEdit::SetRight(created, *right, RightState::Given);
        edit(store, admin, given, None).unwrap();
    }
    created
}

fn root(store: &SqliteStore) -> UserId {
    let user = crate::auth::login::UserLookup::user_by_key(store, &key(1));
    user.unwrap().unwrap().id
}

fn give(
    store: &mut SqliteStore,
    by: UserId,
    to: UserId,
    role: RoleId,
) -> Result<Effect, ErrorCode> {
    hand(
        store,
        by,
        (to, Met::in_voice(true), Gesture::GiveRole(role)),
        Timestamp(5),
    )
    .map_err(ErrorCode::from)
}

fn take(
    store: &mut SqliteStore,
    by: UserId,
    to: UserId,
    role: RoleId,
) -> Result<Effect, ErrorCode> {
    hand(
        store,
        by,
        (to, Met::in_voice(true), Gesture::TakeRole(role)),
        Timestamp(5),
    )
    .map_err(ErrorCode::from)
}

/// Those who receive a full state after this change, among the users created by
/// these tests.
fn change(store: &mut SqliteStore, by: UserId, change: RoleEdit) -> Result<Vec<UserId>, ErrorCode> {
    let change = edit(store, by, change, None).map_err(ErrorCode::from)?;
    let users = (1..10).map(|id| UserId::new(id).unwrap());
    Ok(users.filter(|user| change.calls_for_state(*user)).collect())
}

/// F594: promoted, demoted; giving a role that they have changes nothing, and
/// the last admin stays one, whether they ask it for themselves or not.
#[test]
fn the_last_admin_keeps_their_role() {
    let (mut store, root) = server();
    let bob = create(&mut store, 2);
    let admin = id(ADMIN);
    assert_eq!(take(&mut store, root, bob, admin), Ok(Effect::Unchanged));
    assert_eq!(give(&mut store, root, root, admin), Ok(Effect::Unchanged));
    assert_eq!(
        take(&mut store, root, root, admin),
        Err(ErrorCode::InvalidState)
    );
    assert_eq!(give(&mut store, root, bob, admin), Ok(Effect::Changed));
    assert_eq!(store.admin_keys().unwrap(), [key(1), key(2)]);
    assert_eq!(take(&mut store, bob, root, admin), Ok(Effect::Changed));
    assert_eq!(store.admin_keys().unwrap(), [key(2)]);
    assert!(store.roles_now().unwrap().is_visitor(root));
    assert_eq!(
        take(&mut store, bob, bob, admin),
        Err(ErrorCode::InvalidState)
    );
    let unknown = UserId::new(99).unwrap();
    assert_eq!(
        give(&mut store, bob, unknown, admin),
        Err(ErrorCode::NotFound)
    );
}

/// F593: whoever arrives is a visitor, and is one again once their only role is
/// taken back; the roles of the visitors and of everybody are never given.
#[test]
fn a_newcomer_is_a_visitor_until_given_a_role() {
    let (mut store, root) = server();
    let bob = create(&mut store, 2);
    let visits = |store: &SqliteStore| store.roles_now().unwrap().is_visitor(bob);
    assert!(visits(&store));
    assert_eq!(give(&mut store, root, bob, id(MEMBER)), Ok(Effect::Changed));
    assert!(!visits(&store));
    assert_eq!(take(&mut store, root, bob, id(MEMBER)), Ok(Effect::Changed));
    assert!(visits(&store));
    for never in [VISITOR, EVERYONE] {
        let given = give(&mut store, root, bob, id(never));
        assert_eq!(given, Err(ErrorCode::InvalidState));
        let taken = take(&mut store, root, bob, id(never));
        assert_eq!(taken, Err(ErrorCode::InvalidState));
    }
}

/// F594: a role is given by the rights that it gives now, its parents'
/// included: as soon as one of them is more than what the giver has, no more.
#[test]
fn a_role_that_gained_a_right_is_no_longer_given() {
    let (mut store, root) = server();
    let [giver, bob] = [2, 3].map(|n| create(&mut store, n));
    let givers = role(
        &mut store,
        "donneurs",
        id(EVERYONE),
        &[ServerRight::GiveRoles],
    );
    let parent = role(&mut store, "parent", id(EVERYONE), &[]);
    let child = role(&mut store, "enfant", parent, &[]);
    give(&mut store, root, giver, givers).unwrap();
    assert_eq!(give(&mut store, giver, bob, child), Ok(Effect::Changed));
    assert_eq!(take(&mut store, giver, bob, child), Ok(Effect::Changed));
    let set = |state| RoleEdit::SetRight(parent, ServerRight::ManageMembers, state);
    assert_eq!(change(&mut store, root, set(RightState::Given)), Ok(vec![]));
    assert_eq!(
        give(&mut store, giver, bob, child),
        Err(ErrorCode::Forbidden)
    );
    give(&mut store, root, bob, child).unwrap();
    assert_eq!(
        take(&mut store, giver, bob, child),
        Err(ErrorCode::Forbidden)
    );
    // Taken back from the parent, the same people may again; whoever lost
    // the right is told.
    let changed = change(&mut store, root, set(RightState::NotGiven));
    assert_eq!(changed, Ok(vec![bob]));
    assert_eq!(take(&mut store, giver, bob, child), Ok(Effect::Changed));
    // Their own role is not theirs to change, even to lose it.
    assert_eq!(
        take(&mut store, giver, giver, givers),
        Err(ErrorCode::Forbidden)
    );
}

/// F594: whoever may give the roles never comes to have, nor to give to an
/// accomplice, a right that they had not, by any sequence of requests.
#[test]
fn no_sequence_of_gifts_adds_a_right() {
    let (mut store, root) = server();
    let [giver, friend] = [2, 3].map(|n| create(&mut store, n));
    let own = [ServerRight::GiveRoles, ServerRight::ManageGifs];
    let givers = role(&mut store, "donneurs", id(EVERYONE), &own);
    let mut every = vec![id(ADMIN), id(MEMBER), givers];
    for (n, right) in ServerRight::ALL.into_iter().enumerate() {
        every.push(role(
            &mut store,
            &format!("seul{n}"),
            id(EVERYONE),
            &[right],
        ));
        every.push(role(&mut store, &format!("fils{n}"), givers, &[right]));
    }
    give(&mut store, root, giver, givers).unwrap();
    // Three rounds: what the second gets could serve the first.
    for _ in 0..3 {
        for role in &every {
            for (by, to) in [
                (giver, friend),
                (friend, giver),
                (giver, giver),
                (friend, friend),
            ] {
                let _ = give(&mut store, by, to, *role);
            }
        }
    }
    let roles = store.roles_now().unwrap();
    for user in [giver, friend] {
        let powers = roles.powers_of(user).unwrap();
        for right in ServerRight::ALL {
            assert!(!powers.has(right) || own.contains(&right), "{right:?}");
        }
    }
    // They did use what they may.
    assert!(
        roles
            .powers_of(friend)
            .unwrap()
            .has(ServerRight::ManageGifs)
    );
}

/// F595: two admins make each of two roles the parent of the other: the
/// second one is judged on what the first wrote.
#[test]
fn of_two_crossed_parents_the_second_is_refused() {
    let (mut store, root) = server();
    let first = role(&mut store, "un", id(EVERYONE), &[]);
    let second = role(&mut store, "deux", id(EVERYONE), &[]);
    let under = |role, parent| RoleEdit::SetParent(role, parent);
    assert_eq!(change(&mut store, root, under(first, second)), Ok(vec![]));
    let crossed = change(&mut store, root, under(second, first));
    assert_eq!(crossed, Err(ErrorCode::RoleCycle));
    let roles = store.roles_now().unwrap();
    assert_eq!(roles.role(second).unwrap().parent, Some(id(EVERYONE)));
}

/// F596: a deleted role leaves its children to its parent and its holders
/// without it; F592: only an admin changes the roles.
#[test]
fn a_role_is_deleted_by_an_admin_only() {
    let (mut store, root) = server();
    let bob = create(&mut store, 2);
    let gifs = [ServerRight::ManageGifs];
    let parent = role(&mut store, "parent", id(EVERYONE), &gifs);
    let middle = role(&mut store, "milieu", parent, &[ServerRight::GiveRoles]);
    let child = role(&mut store, "enfant", middle, &[]);
    give(&mut store, root, bob, child).unwrap();
    for refused in [
        RoleEdit::Delete(middle),
        RoleEdit::Move(middle, Position(0)),
        RoleEdit::SetRight(child, ServerRight::SeeMembers, RightState::Given),
    ] {
        assert_eq!(change(&mut store, bob, refused), Err(ErrorCode::Forbidden));
    }
    assert_eq!(
        change(&mut store, root, RoleEdit::Delete(middle)),
        Ok(vec![bob])
    );
    let roles = store.roles_now().unwrap();
    assert_eq!(roles.role(child).unwrap().parent, Some(parent));
    let powers = roles.powers_of(bob).unwrap();
    assert!(powers.has(ServerRight::ManageGifs) && !powers.has(ServerRight::GiveRoles));
    assert_eq!(
        change(&mut store, root, RoleEdit::Delete(child)),
        Ok(vec![bob])
    );
    assert!(store.roles_now().unwrap().is_visitor(bob));
}
