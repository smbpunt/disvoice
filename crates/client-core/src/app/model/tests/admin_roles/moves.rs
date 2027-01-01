//! Order of the roles (F595): where a drop and the arrows of the keyboard take
//! one, among those the admins created.

use disvoice_protocol::Position;

use super::*;
use crate::app::intent::{Arrow, RoleSpot};

fn to(id: u64, position: u32) -> Option<RoleRequest> {
    Some(RoleRequest::MoveRole {
        role_id: role(id),
        position: Position(position),
    })
}

/// F595: a role goes on either side of another, or to an end; the position
/// does not count it. A line shows only where it moves.
#[test]
fn a_role_is_dropped_where_the_line_is() {
    use RoleSpot::{After, Before, First, Last};
    let cases = [
        (HELPER, After(role(MODERATOR)), to(HELPER, 1)),
        (HELPER, Before(role(MEMBER)), to(HELPER, 1)),
        (HELPER, After(role(MEMBER)), to(HELPER, 2)),
        (HELPER, Last, to(HELPER, 2)),
        (MEMBER, Before(role(HELPER)), to(MEMBER, 0)),
        (MEMBER, First, to(MEMBER, 0)),
        (MEMBER, After(role(HELPER)), to(MEMBER, 1)),
        // Its own place, from each side.
        (HELPER, First, None),
        (HELPER, Before(role(MODERATOR)), None),
        (MODERATOR, After(role(HELPER)), None),
        (MODERATOR, After(role(MODERATOR)), None),
        (MEMBER, Last, None),
        // A built-in role does not move, nor is one a place.
        (ADMIN, Last, None),
        (EVERYONE, First, None),
        (HELPER, Before(role(VISITOR)), None),
        // A role that is gone.
        (99, First, None),
    ];
    for (moved, spot, expected) in cases {
        let mut harness = tab();
        let line = view(&harness).moves(role(moved), spot);
        assert_eq!(line, expected.is_some(), "{moved} {spot:?}");
        let sent = act(&mut harness, AdminRoleIntent::Drop(role(moved), spot));
        assert_eq!(sent, expected, "{moved} {spot:?}");
    }
}

/// F595: ↑ and ↓ move by one place, not past the built-in roles; a key held
/// waits for the server, which answers by the new order or by a refusal.
#[test]
fn the_arrows_move_a_role_by_one_place() {
    let mut harness = tab();
    let push = |harness: &mut Harness, id, arrow| {
        let action = AdminRoleIntent::Push(role(id), arrow);
        act(harness, action)
    };
    assert_eq!(push(&mut harness, HELPER, Arrow::Up), None);
    assert_eq!(push(&mut harness, MEMBER, Arrow::Down), None);
    assert_eq!(push(&mut harness, HELPER, Arrow::Down), to(HELPER, 1));
    assert_eq!(push(&mut harness, HELPER, Arrow::Down), None);
    let mut roles = chain();
    roles.swap(0, 1);
    harness.message(A, told(&roles));
    assert_eq!(push(&mut harness, HELPER, Arrow::Down), to(HELPER, 2));
    refuse(&mut harness, AdminAction::MoveRole, ErrorCode::Forbidden);
    assert_eq!(push(&mut harness, HELPER, Arrow::Up), to(HELPER, 0));
}
