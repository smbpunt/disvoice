//! Rules of the conversations, in pure logic: the pair of a direct message
//! and who receives an event of a conversation. The rights come from
//! `rights::direct`.

use disvoice_protocol::{
    MAX_CONVERSATION_PARTICIPANTS, MAX_GROUPS_PER_MEMBER, MessageId, Timestamp, UserId,
};

use crate::hub::Reader;
use crate::rights::direct::{self, Seat};

/// The two members of a direct message, in order: one conversation per
/// pair (F315).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Pair {
    /// Smaller identifier.
    pub(crate) low: UserId,
    /// Greater identifier.
    pub(crate) high: UserId,
}

impl Pair {
    /// Pair of two distinct members, whatever their order; `None` for a
    /// member alone.
    pub(crate) fn of(first: UserId, second: UserId) -> Option<Self> {
        match first.cmp(&second) {
            std::cmp::Ordering::Less => Some(Self {
                low: first,
                high: second,
            }),
            std::cmp::Ordering::Greater => Some(Self {
                low: second,
                high: first,
            }),
            std::cmp::Ordering::Equal => None,
        }
    }
}

/// Participants who receive an event of the conversation about message
/// `about` (or about the conversation itself, `None`), each with the policy
/// of the conversation for them (F320, F325).
pub(crate) fn readers(seats: &[Seat], about: Option<MessageId>) -> Vec<Reader> {
    seats
        .iter()
        .filter(|seat| direct::receives(**seat, about))
        .map(|seat| Reader {
            user: seat.user,
            policy: direct::seat_policy(*seat),
        })
        .collect()
}

/// Participants other than `actor` who receive what `actor` does there:
/// their "typing" (`about` is `None`), their reading of a message, a change
/// to the group (F320, F327, F328).
pub(crate) fn others(seats: &[Seat], actor: UserId, about: Option<MessageId>) -> Vec<Reader> {
    let mut readers = readers(seats, about);
    readers.retain(|reader| reader.user != actor);
    readers
}

/// Can a group of `participants` take one more (F318)?
pub(crate) fn has_room(participants: usize) -> bool {
    participants < MAX_CONVERSATION_PARTICIPANTS
}

/// Can a member who takes part in `groups` groups join one more (F318)?
pub(crate) fn within_group_limit(groups: usize) -> bool {
    groups < MAX_GROUPS_PER_MEMBER
}

/// A participant who could manage the group.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Candidate {
    /// Participant.
    pub(crate) user: UserId,
    /// Arrival in the group.
    pub(crate) joined_at: Timestamp,
    /// Banned from the server now.
    pub(crate) banned: bool,
    /// May they write privately, and so manage a group (F603)?
    pub(crate) converses: bool,
}

/// Next manager of a group among the remaining participants (F319): the
/// oldest who is not banned and may manage it (F603), by arrival then
/// identifier; failing that, the oldest who is not banned; if only banned
/// members remain, the oldest of them; `None` if nobody remains.
pub(crate) fn next_manager(remaining: &[Candidate]) -> Option<UserId> {
    let best = remaining.iter().min_by_key(|candidate| {
        let arrival = (candidate.joined_at, candidate.user);
        (candidate.banned, !candidate.converses, arrival)
    });
    best.map(|candidate| candidate.user)
}

/// Who takes over group `written` to or not from a manager who leaves or
/// is banned: `next_manager` among `remaining`; nobody for a group without
/// any message, which exists for its creator only and never changes hands
/// (F319, F322).
pub(crate) fn successor(remaining: &[Candidate], written: bool) -> Option<UserId> {
    next_manager(remaining).filter(|_| written)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rights::HistoryFloor;
    use crate::rights::direct::Listing;

    fn user(id: u64) -> UserId {
        UserId::new(id).unwrap()
    }

    #[test]
    fn a_pair_is_the_same_both_ways() {
        let pair = Pair::of(user(7), user(3)).unwrap();
        assert_eq!(pair, Pair::of(user(3), user(7)).unwrap());
        assert_eq!((pair.low, pair.high), (user(3), user(7)));
        assert_eq!(Pair::of(user(3), user(3)), None);
    }

    /// F325: a participant who hid the conversation receives nothing; F320:
    /// nothing under the floor.
    #[test]
    fn only_shown_participants_above_their_floor_read() {
        let seat = |id, floor, listing| Seat {
            user: user(id),
            floor: HistoryFloor::new(floor),
            listing,
        };
        let seats = [
            seat(1, 0, Listing::Shown),
            seat(2, 0, Listing::Hidden),
            seat(3, 9, Listing::Shown),
        ];
        let users = |about| -> Vec<UserId> {
            readers(&seats, about)
                .into_iter()
                .map(|reader| reader.user)
                .collect()
        };
        assert_eq!(users(Some(MessageId::new(5).unwrap())), [user(1)]);
        assert_eq!(users(Some(MessageId::new(10).unwrap())), [user(1), user(3)]);
        assert_eq!(users(None), [user(1), user(3)]);
        let others: Vec<UserId> = others(&seats, user(1), None)
            .into_iter()
            .map(|reader| reader.user)
            .collect();
        assert_eq!(others, [user(3)], "never the actor");
    }

    /// F318: 10 participants at most, 100 groups per member.
    #[test]
    fn a_group_is_full_at_ten_and_a_member_at_a_hundred_groups() {
        assert!(has_room(9));
        assert!(!has_room(10));
        assert!(within_group_limit(99));
        assert!(!within_group_limit(100));
    }

    /// F322: an empty group never changes hands.
    #[test]
    fn an_empty_group_has_no_successor() {
        let one = [Candidate {
            user: user(2),
            joined_at: Timestamp(0),
            banned: false,
            converses: true,
        }];
        assert_eq!(successor(&one, true), Some(user(2)));
        assert_eq!(successor(&one, false), None);
    }

    /// F319: the oldest participant not banned, by arrival then identifier;
    /// the oldest banned one when only banned ones remain.
    #[test]
    fn the_oldest_participant_becomes_manager() {
        let candidate = |id, at, banned| Candidate {
            user: user(id),
            joined_at: Timestamp(at),
            banned,
            converses: true,
        };
        assert_eq!(next_manager(&[]), None);
        let group = [
            candidate(5, 20, false),
            candidate(4, 10, true),
            candidate(9, 10, false),
            candidate(3, 10, false),
        ];
        assert_eq!(next_manager(&group), Some(user(3)));
        let banned = [candidate(5, 20, true), candidate(4, 30, true)];
        assert_eq!(next_manager(&banned), Some(user(5)));
    }

    /// F603: a visitor manages nothing; one takes over only from nobody else.
    #[test]
    fn a_visitor_takes_over_last() {
        let candidate = |id, at, converses| Candidate {
            user: user(id),
            joined_at: Timestamp(at),
            banned: false,
            converses,
        };
        let group = [candidate(2, 10, false), candidate(3, 20, true)];
        assert_eq!(next_manager(&group), Some(user(3)));
        let banned = Candidate {
            banned: true,
            ..group[1]
        };
        assert_eq!(next_manager(&[group[0], banned]), Some(user(2)));
    }
}
