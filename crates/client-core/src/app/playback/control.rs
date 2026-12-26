//! Who controls an item (F522), to show or grey the buttons and to know what
//! a gesture in the player is worth. The server checks each request and
//! remains the judge.

use disvoice_protocol::{Role, UserId};

/// What I may do to an item.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Control {
    /// Mine: what I do holds for everyone.
    Mine,
    /// Not mine: what I do in the player holds for me alone.
    Others,
}

/// The rule: the requester while they are in the channel, an admin always,
/// and everybody in the channel once the requester is gone.
pub(crate) fn control(
    (me, role): (UserId, Role),
    requester: UserId,
    present: &[UserId],
) -> Control {
    let mine = match role {
        Role::Admin => true,
        Role::Member if present.contains(&requester) => me == requester,
        Role::Member => present.contains(&me),
    };
    if mine { Control::Mine } else { Control::Others }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn user(id: u64) -> UserId {
        UserId::new(id).unwrap()
    }

    /// F522, case by case; requester 7, me 1.
    #[test]
    fn the_requester_an_admin_or_everyone_once_they_left() {
        let (me, other, requester) = (user(1), user(2), user(7));
        let cases: [(Role, UserId, &[UserId], Control); 6] = [
            (Role::Member, me, &[me], Control::Mine),
            (Role::Member, requester, &[me, requester], Control::Others),
            (Role::Admin, requester, &[me, requester], Control::Mine),
            (Role::Admin, requester, &[requester], Control::Mine),
            (Role::Member, requester, &[me, other], Control::Mine),
            // Neither of us is in the channel.
            (Role::Member, requester, &[other], Control::Others),
        ];
        for (role, asked_by, present, expected) in cases {
            let found = control((me, role), asked_by, present);
            assert_eq!(found, expected, "{role:?} {asked_by:?} {present:?}");
        }
    }

    /// F522: a requester who comes back takes the hand again.
    #[test]
    fn the_requester_who_comes_back_takes_the_hand_again() {
        let (me, requester) = (user(1), user(7));
        let member = (me, Role::Member);
        assert_eq!(control(member, requester, &[me]), Control::Mine);
        assert_eq!(
            control(member, requester, &[me, requester]),
            Control::Others
        );
    }
}
