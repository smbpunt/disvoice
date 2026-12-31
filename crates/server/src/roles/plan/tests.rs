use super::*;
use crate::rights::fixtures::{
    ADMIN, EVERYONE, MEMBER, VISITOR, custom, id, initial, with_built_in,
};

/// A chain: 12 has the rights of 11, which has those of 10.
fn chain() -> Vec<Role> {
    with_built_in(vec![
        custom(12, 11, &[ServerRight::ManageGifs]),
        custom(11, 10, &[]),
        custom(10, EVERYONE, &[ServerRight::ManageMembers]),
        custom(20, EVERYONE, &[]),
    ])
}

fn new_role(name: &str, parent: u64) -> NewRole {
    NewRole {
        name: RoleName::new(name).unwrap(),
        color: RoleColor::Green,
        parent: id(parent),
    }
}

fn saved(list: &[Role], edit: RoleEdit) -> Vec<Role> {
    match plan(list, edit) {
        Ok(Plan::Save(list)) => list,
        other => panic!("not saved: {other:?}"),
    }
}

fn ids(list: &[Role]) -> Vec<u64> {
    list.iter().map(|role| role.id.get()).collect()
}

/// F595: a role is created just above its parent, or above the visitors when
/// its parent is everybody.
#[test]
fn a_new_role_comes_just_above_its_parent() {
    for (parent, rank) in [(12, 1), (11, 2), (10, 3), (EVERYONE, 5)] {
        let created = plan(&chain(), RoleEdit::Create(new_role("neuf", parent)));
        let expected = Plan::Create(new_role("neuf", parent), rank);
        assert_eq!(created, Ok(expected), "{parent}");
    }
    let mut list = chain();
    list.insert(5, custom(30, EVERYONE, &[]));
    assert_eq!(ids(&list), [ADMIN, 12, 11, 10, 20, 30, VISITOR, EVERYONE]);
}

/// F595: the admins and the visitors are nobody's parent, and an unknown role
/// neither.
#[test]
fn only_everyone_and_the_created_roles_are_parents() {
    let refusals = [
        (ADMIN, RoleRefused::Parent),
        (VISITOR, RoleRefused::Parent),
        (99, RoleRefused::Unknown),
    ];
    for (parent, refused) in refusals {
        let created = plan(&chain(), RoleEdit::Create(new_role("neuf", parent)));
        assert_eq!(created, Err(refused));
        let moved = plan(&chain(), RoleEdit::SetParent(id(20), id(parent)));
        assert_eq!(moved, Err(refused));
    }
}

/// F595: a role never has the rights of itself, directly or by a detour; the
/// place of a role does not depend on its parent.
#[test]
fn no_role_descends_from_itself() {
    let list = chain();
    for (role, parent) in [(10, 10), (10, 11), (10, 12), (11, 12)] {
        let looped = plan(&list, RoleEdit::SetParent(id(role), id(parent)));
        assert_eq!(looped, Err(RoleRefused::Cycle), "{role} under {parent}");
    }
    for (role, parent) in [(12, 10), (12, EVERYONE), (20, 12), (10, 20)] {
        let list = saved(&list, RoleEdit::SetParent(id(role), id(parent)));
        assert_eq!(ids(&list), ids(&chain()));
        let moved = list.iter().find(|known| known.id == id(role)).unwrap();
        assert_eq!(moved.parent, Some(id(parent)));
    }
}

/// F592: 50 roles, the built-in ones included.
#[test]
fn the_fifty_first_role_is_refused() {
    let mut between: Vec<Role> = (10..56).map(|n| custom(n, EVERYONE, &[])).collect();
    let create = || RoleEdit::Create(new_role("neuf", EVERYONE));
    assert_eq!(with_built_in(between.clone()).len(), MAX_ROLES - 1);
    assert!(plan(&with_built_in(between.clone()), create()).is_ok());
    between.push(custom(56, EVERYONE, &[]));
    let full = with_built_in(between);
    assert_eq!(full.len(), MAX_ROLES);
    assert_eq!(plan(&full, create()), Err(RoleRefused::TooMany));
}

/// F592: two roles never have the same name, whatever the case; a role may
/// change the case of its own.
#[test]
fn a_name_is_taken_whatever_its_case() {
    let list = initial();
    let taken = plan(&list, RoleEdit::Create(new_role("MEMBRE", EVERYONE)));
    assert_eq!(taken, Err(RoleRefused::NameTaken));
    let name = |name| RoleName::new(name).unwrap();
    let taken = plan(&list, RoleEdit::Rename(id(VISITOR), name("membre")));
    assert_eq!(taken, Err(RoleRefused::NameTaken));
    let list = saved(&list, RoleEdit::Rename(id(MEMBER), name("MEMBRE")));
    assert_eq!(list[1].name, name("MEMBRE"));
}

/// F593: the built-in roles are renamed and change color, and nothing else;
/// everybody's gives rights, those of the admins and the visitors are fixed.
#[test]
fn a_built_in_role_only_changes_name_and_color() {
    let list = chain();
    for role in [ADMIN, VISITOR, EVERYONE] {
        let renamed = RoleEdit::Rename(id(role), RoleName::new("autre").unwrap());
        assert!(plan(&list, renamed).is_ok());
        assert!(plan(&list, RoleEdit::SetColor(id(role), RoleColor::Pink)).is_ok());
        for refused in [
            RoleEdit::Delete(id(role)),
            RoleEdit::Move(id(role), Position(1)),
            RoleEdit::SetParent(id(role), id(10)),
        ] {
            assert_eq!(plan(&list, refused), Err(RoleRefused::BuiltIn));
        }
        let given = RoleEdit::SetRight(id(role), ServerRight::ManageGifs, RightState::Given);
        let expected = match role {
            EVERYONE => None,
            _ => Some(RoleRefused::Rights),
        };
        assert_eq!(plan(&list, given).err(), expected);
    }
}

#[test]
fn a_right_is_given_then_taken_back() {
    let edit = |state| RoleEdit::SetRight(id(10), ServerRight::ManageGifs, state);
    let given = saved(&chain(), edit(RightState::Given));
    let rights = OwnRights::of(&[ServerRight::ManageGifs, ServerRight::ManageMembers]);
    assert_eq!(given[3].rights, rights);
    // Twice changes nothing.
    assert_eq!(saved(&given, edit(RightState::Given)), given);
    assert_eq!(saved(&given, edit(RightState::NotGiven)), chain());
}

/// F595: moved among the created roles only, bounded to their number.
#[test]
fn a_role_moves_among_the_created_ones() {
    for (position, order) in [
        (0, [20, 12, 11, 10]),
        (1, [12, 20, 11, 10]),
        (3, [12, 11, 10, 20]),
        (99, [12, 11, 10, 20]),
    ] {
        let moved = saved(&chain(), RoleEdit::Move(id(20), Position(position)));
        let mut expected = vec![ADMIN];
        expected.extend(order);
        expected.extend([VISITOR, EVERYONE]);
        assert_eq!(ids(&moved), expected, "{position}");
    }
    let alone = with_built_in(vec![custom(10, EVERYONE, &[])]);
    let moved = saved(&alone, RoleEdit::Move(id(10), Position(4)));
    assert_eq!(moved, alone);
}

/// F596: the children of a deleted role take its parent.
#[test]
fn the_children_of_a_deleted_role_go_to_its_parent() {
    let Ok(Plan::Delete(left, gone)) = plan(&chain(), RoleEdit::Delete(id(11))) else {
        panic!("deleted");
    };
    assert_eq!(gone, id(11));
    assert_eq!(ids(&left), [ADMIN, 12, 10, 20, VISITOR, EVERYONE]);
    assert_eq!(left[1].parent, Some(id(10)));
    let unknown = plan(&chain(), RoleEdit::Delete(id(99)));
    assert_eq!(unknown, Err(RoleRefused::Unknown));
}
