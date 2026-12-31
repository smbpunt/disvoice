//! Who controls an item (F522), to show or grey the buttons and to know what
//! a gesture in the player is worth. The server checks each request and
//! remains the judge.

use disvoice_protocol::{ChannelId, UserId};

use crate::state::ServerState;
use crate::state::rights::ChannelAction;

/// What I may do to an item.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Control {
    /// Mine: what I do holds for everyone.
    Mine,
    /// Not mine: what I do in the player holds for me alone.
    Others,
}

/// Who asks to control an item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Controller {
    user: UserId,
    /// Has the right to control the items of others.
    any: bool,
}

impl Controller {
    /// Me, in this voice channel.
    pub(crate) fn of(state: &ServerState, channel: ChannelId) -> Self {
        Self {
            user: state.user_id(),
            any: state.may_in(channel, ChannelAction::ControlPlayback),
        }
    }
}

/// The rule: the requester while they are in the channel, whoever has
/// the right to control the items of others always,
/// and everybody in the channel once the requester is gone.
pub(crate) fn control(me: Controller, requester: UserId, present: &[UserId]) -> Control {
    let mine = if me.any {
        true
    } else if present.contains(&requester) {
        me.user == requester
    } else {
        present.contains(&me.user)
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
        let (member, admin) = (false, true);
        let cases: [(bool, UserId, &[UserId], Control); 6] = [
            (member, me, &[me], Control::Mine),
            (member, requester, &[me, requester], Control::Others),
            (admin, requester, &[me, requester], Control::Mine),
            (admin, requester, &[requester], Control::Mine),
            (member, requester, &[me, other], Control::Mine),
            // Neither of us is in the channel.
            (member, requester, &[other], Control::Others),
        ];
        for (any, asked_by, present, expected) in cases {
            let found = control(Controller { user: me, any }, asked_by, present);
            assert_eq!(found, expected, "{any} {asked_by:?} {present:?}");
        }
    }

    /// F522: a requester who comes back takes the hand again.
    #[test]
    fn the_requester_who_comes_back_takes_the_hand_again() {
        let (me, requester) = (user(1), user(7));
        let member = Controller {
            user: me,
            any: false,
        };
        assert_eq!(control(member, requester, &[me]), Control::Mine);
        assert_eq!(
            control(member, requester, &[me, requester]),
            Control::Others
        );
    }
}
