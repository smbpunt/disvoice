//! Rules of the conversations, in pure logic: the pair of a direct message
//! and who receives an event of a conversation. The rights come from
//! `rights::direct`.

use disvoice_protocol::{MessageId, UserId};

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
    }
}
