//! F586: what makes a member seen, on the pure roster.

use crate::rights::fixtures::Rank;
use crate::rights::table_of;
use crate::server_info::Layout;
use disvoice_protocol::{ChannelId, DisconnectReason, OnlineUser, ServerMessage, Status, UserId};
use tokio::sync::mpsc;

use super::super::tests::{limit, roster, user};
use super::super::{OnlineSession, Roster, ServerFull};
use crate::hub::sightings::OfflineMembers::{self, Joined, Same, StaffJoined};
use crate::hub::sightings::Passage::{self, Arrival, Departure};
use crate::rights::Powers;

const NOTED: [Status; 3] = [Status::Online, Status::Away, Status::DoNotDisturb];

fn session(id: u64, status: Status) -> OnlineSession {
    let user = OnlineUser { status, ..user(id) };
    OnlineSession {
        powers: Powers::member(),
        ..OnlineSession::new(user)
    }
}

/// Where one sits in voice.
fn seat() -> Option<ChannelId> {
    ChannelId::new(1).ok()
}

fn id(id: u64) -> UserId {
    user(id).user_id
}

/// Joins with a queue of `room` messages; its number and its queue.
fn join_with(
    roster: &mut Roster,
    who: u64,
    status: Status,
    room: usize,
) -> (u64, mpsc::Receiver<ServerMessage>) {
    let (outbox, inbox) = mpsc::channel(room);
    let joined = roster.join(session(who, status), outbox, limit(5));
    (joined.unwrap().serial, inbox)
}

fn join(roster: &mut Roster, who: u64, status: Status) -> u64 {
    join_with(roster, who, status, 16).0
}

/// Who was seen since the last call.
fn seen(roster: &mut Roster) -> Vec<(u64, Passage)> {
    let sightings = roster.take_sightings().0.into_iter();
    sightings.map(|s| (s.user_id.get(), s.passage)).collect()
}

#[test]
fn a_shown_session_is_seen_coming_and_leaving() {
    for status in NOTED {
        let mut roster = roster();
        let serial = join(&mut roster, 1, status);
        assert_eq!(seen(&mut roster), [(1, Arrival)], "{status:?}");
        assert!(roster.leave(id(1), serial));
        assert_eq!(seen(&mut roster), [(1, Departure)], "{status:?}");
        assert!(!roster.leave(id(1), serial));
        assert!(seen(&mut roster).is_empty(), "already gone");
    }
}

/// Neither its arrival, nor its voice seat, nor its departure, however it
/// ends.
#[test]
fn an_invisible_session_is_never_seen() {
    let mut roster = roster();
    let (serial, _inbox) = join_with(&mut roster, 1, Status::Invisible, 16);
    roster.set_seat(id(1), seat());
    roster.set_status(id(1), serial, Status::Invisible);
    roster.set_seat(id(1), None);
    roster.follow(table_of(2, &[(1, Rank::Admin)], Layout::default()));
    let standing = roster.standing_of(id(1));
    assert_eq!(standing.map(|(powers, _)| powers), Some(Powers::admin()));
    assert!(roster.leave(id(1), serial));
    join(&mut roster, 1, Status::Invisible);
    roster.set_seat(id(1), seat());
    assert!(roster.disconnect(id(1), DisconnectReason::Kicked));
    join(&mut roster, 1, Status::Invisible);
    roster.clear();
    assert!(seen(&mut roster).is_empty());
}

/// Turning invisible is a departure, coming back an arrival, in voice or not;
/// between two shown statuses, nothing.
#[test]
fn turning_invisible_is_a_departure() {
    for in_voice in [false, true] {
        let mut roster = roster();
        let serial = join(&mut roster, 1, Status::Online);
        roster.set_seat(id(1), seat().filter(|_| in_voice));
        seen(&mut roster);
        for (status, expected) in [
            (Status::Away, None),
            (Status::Invisible, Some((1, Departure))),
            (Status::Invisible, None),
            (Status::DoNotDisturb, Some((1, Arrival))),
            (Status::Online, None),
        ] {
            roster.set_status(id(1), serial, status);
            let expected: Vec<_> = expected.into_iter().collect();
            assert_eq!(seen(&mut roster), expected, "{status:?} {in_voice}");
        }
        roster.set_status(id(1), serial + 1, Status::Invisible);
        assert!(seen(&mut roster).is_empty(), "not the current session");
        roster.set_status(id(1), serial, Status::Invisible);
        seen(&mut roster);
        roster.leave(id(1), serial);
        assert!(seen(&mut roster).is_empty(), "left invisible");
    }
}

/// A replacing session decides; the end of the replaced one says nothing.
#[test]
fn a_replaced_session_is_seen_through_the_new_one() {
    for (old, new, expected) in [
        (Status::Online, Status::Away, Some((1, Arrival))),
        (Status::Online, Status::Invisible, Some((1, Departure))),
        (Status::Invisible, Status::Online, Some((1, Arrival))),
        (Status::Invisible, Status::Invisible, None),
    ] {
        let mut roster = roster();
        let replaced = join(&mut roster, 1, old);
        seen(&mut roster);
        join(&mut roster, 1, new);
        let expected: Vec<_> = expected.into_iter().collect();
        assert_eq!(seen(&mut roster), expected, "{old:?} then {new:?}");
        assert!(!roster.leave(id(1), replaced));
        assert!(seen(&mut roster).is_empty(), "{old:?} then {new:?}");
    }
}

#[test]
fn a_refused_session_is_not_seen() {
    let mut roster = roster();
    join(&mut roster, 1, Status::Invisible);
    let (outbox, _inbox) = mpsc::channel(1);
    let refused = roster.join(session(2, Status::Online), outbox, limit(1));
    assert_eq!(refused.unwrap_err(), ServerFull);
    assert!(seen(&mut roster).is_empty());
}

/// Disconnected by an admin, cut because it no longer reads, or still there
/// when the server stops: a departure each time, for the shown ones.
#[test]
fn every_way_out_is_a_departure() {
    let mut roster = roster();
    join(&mut roster, 1, Status::Online);
    let (_, _full) = join_with(&mut roster, 2, Status::Online, 1);
    let (_, _full_too) = join_with(&mut roster, 3, Status::Invisible, 1);
    let (_, _inbox) = join_with(&mut roster, 4, Status::Away, 16);
    seen(&mut roster);
    assert!(roster.disconnect(id(1), DisconnectReason::Kicked));
    assert_eq!(seen(&mut roster), [(1, Departure)]);
    let message = ServerMessage::UserDisconnected { user_id: id(9) };
    roster.broadcast(None, &message);
    assert_eq!(seen(&mut roster), [(2, Departure)]);
    roster.clear();
    assert_eq!(seen(&mut roster), [(4, Departure)]);
}

/// What became of the offline members since the last call.
fn offline(roster: &mut Roster) -> OfflineMembers {
    roster.take_sightings().1
}

/// Someone joins the offline members exactly when the others stop seeing
/// them. X177: an invisible member in voice only does at the voice exit,
/// which is not a departure.
#[test]
fn someone_is_offline_once_the_others_no_longer_see_them() {
    let mut roster = roster();
    let serial = join(&mut roster, 1, Status::Online);
    assert_eq!(offline(&mut roster), Same);
    roster.set_status(id(1), serial, Status::Away);
    assert_eq!(offline(&mut roster), Same);
    roster.set_seat(id(1), seat());
    roster.set_status(id(1), serial, Status::Invisible);
    let (seen, became) = roster.take_sightings();
    assert_eq!((seen.len(), became), (1, Same), "dated, but still shown");
    roster.set_seat(id(1), None);
    let (seen, became) = roster.take_sightings();
    assert_eq!((seen.len(), became), (0, Joined));
    assert!(roster.leave(id(1), serial));
    assert_eq!(offline(&mut roster), Same, "already offline");
}

/// Whatever ends what the others saw; an invisible session tells nothing
/// of itself.
#[test]
fn every_way_out_of_sight_makes_someone_offline() {
    for (status, in_voice, expected) in [
        (Status::Online, false, Joined),
        (Status::Invisible, false, Same),
        (Status::Invisible, true, Joined),
    ] {
        let enter = |roster: &mut Roster| {
            let serial = join(roster, 1, status);
            roster.set_seat(id(1), seat().filter(|_| in_voice));
            assert_eq!(offline(roster), Same, "{status:?} enters");
            serial
        };
        let mut roster = roster();
        let serial = enter(&mut roster);
        roster.leave(id(1), serial);
        assert_eq!(offline(&mut roster), expected, "{status:?} left");
        enter(&mut roster);
        roster.disconnect(id(1), DisconnectReason::Kicked);
        assert_eq!(offline(&mut roster), expected, "{status:?} kicked");
        enter(&mut roster);
        join(&mut roster, 1, Status::Invisible);
        // The seat of the replaced session shows them until it is freed.
        let shown = if in_voice { Same } else { expected };
        assert_eq!(offline(&mut roster), shown, "{status:?} replaced");
        roster.set_seat(id(1), None);
        let freed = if in_voice { Joined } else { Same };
        assert_eq!(offline(&mut roster), freed, "{status:?} seat freed");
    }
}

/// F602: whoever lists the staff alone hears of the staff alone, even when
/// somebody else left just before.
#[test]
fn a_departure_of_the_staff_is_told_apart() {
    let mut roster = roster();
    let (member, _member_inbox) = join_with(&mut roster, 1, Status::Online, 16);
    let (outbox, _inbox) = mpsc::channel(16);
    let admin = OnlineSession {
        powers: Powers::admin(),
        ..session(2, Status::Online)
    };
    let admin = roster.join(admin, outbox, limit(5)).unwrap().serial;
    assert!(roster.leave(id(2), admin));
    assert!(roster.leave(id(1), member));
    assert_eq!(offline(&mut roster), StaffJoined);
}
