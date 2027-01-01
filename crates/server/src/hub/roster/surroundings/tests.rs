//! What a visitor is told of the others (F602), on the pure roster: user 1
//! sees nobody but the staff, 2 is an admin, 3 and 4 are members, 5 moderates
//! the voice.

use std::collections::HashMap;
use std::sync::Arc;

use disvoice_protocol::{
    AvatarId, ChangedMembers, ChannelId, ChannelType, DisconnectReason, HistoryMode, MemberCount,
    MemberStanding, MessageId, Nickname, OnlineUser, ProfileEvent, RoleEvent, ServerMessage,
    ServerRight, Status, UserId,
};
use tokio::sync::mpsc;

use super::super::tests::{drain, limit, session, user};
use super::super::{AvatarChange, AvatarUpdate, GuestChange, ProfileRevisions, Rename, Roster};
use crate::channel_settings::{OwnSettings, fixtures};
use crate::rights::fixtures::{Rank, standing_of};
use crate::rights::{Acquaintance, Met, Ownership, RightsTable, Traces, table_of};
use crate::server_info::Layout;

const MODERATOR: Rank = Rank::With(ServerRight::ModerateVoice);
const START: [(u64, Rank); 5] = [
    (1, Rank::Visitor),
    (2, Rank::Admin),
    (3, Rank::Member),
    (4, Rank::Member),
    (5, MODERATOR),
];
const TEXT: u64 = 1;
const OPEN: u64 = 2;
const RESERVED: u64 = 3;

type Inbox = mpsc::Receiver<ServerMessage>;

fn id(value: u64) -> UserId {
    UserId::new(value).unwrap()
}

fn place(value: u64) -> Option<ChannelId> {
    ChannelId::new(value).ok()
}

/// A text channel, a voice channel with these settings, and a reserved one.
fn layout(open: OwnSettings) -> Layout {
    let whole = fixtures::with_history(OwnSettings::default(), HistoryMode::Full);
    fixtures::open_layout(vec![
        fixtures::channel(TEXT, ChannelType::Text, whole),
        fixtures::channel(OPEN, ChannelType::Voice, open),
        fixtures::channel(RESERVED, ChannelType::Voice, fixtures::reserved()),
    ])
}

fn ranks(changed: &[(u64, Rank)]) -> Vec<(u64, Rank)> {
    let now = |(user, rank): (u64, Rank)| {
        let changed = changed.iter().find(|(known, _)| *known == user);
        changed.copied().unwrap_or((user, rank))
    };
    START.into_iter().map(now).collect()
}

fn roster() -> Roster {
    let mut roster = Roster::default();
    roster.follow(table_of(1, &START, layout(OwnSettings::default())));
    roster
}

/// This user enters with this status, announced as the registry does.
fn enter(roster: &mut Roster, who: u64, status: Status) -> (u64, Inbox) {
    let rank = START[usize::try_from(who).unwrap() - 1].1;
    let mut session = session(who, rank);
    session.user.status = status;
    let (outbox, inbox) = mpsc::channel(32);
    let joined = roster.join(session, outbox, limit(9)).unwrap();
    roster.announce_join(id(who), joined.was);
    (joined.serial, inbox)
}

/// As the visitor sees this user in voice: one role, no status.
fn in_voice(who: u64, rank: Rank) -> OnlineUser {
    let standing = Acquaintance::Present.standing(&standing_of(rank));
    OnlineUser {
        standing: standing.unwrap(),
        status: Status::Online,
        ..user(who)
    }
}

fn connected(user: OnlineUser) -> ServerMessage {
    ServerMessage::UserConnected { user }
}

fn gone(who: u64) -> ServerMessage {
    ServerMessage::UserDisconnected { user_id: id(who) }
}

fn roles(who: u64, known: Acquaintance, rank: Rank) -> ServerMessage {
    let standing = known.standing(&standing_of(rank)).unwrap();
    let member = MemberStanding {
        user_id: id(who),
        standing,
    };
    let members = ChangedMembers::new(vec![member]).unwrap();
    ServerMessage::Roles(RoleEvent::MemberRolesChanged { members })
}

/// This table, where user 3 can be read in the text channel, or in a
/// conversation with these users.
fn read_in(table: Arc<RightsTable>, traces: Traces) -> Arc<RightsTable> {
    let table = Arc::into_inner(table).unwrap();
    Arc::new(table.with_traces(HashMap::from([(id(3), traces)])))
}

fn in_text() -> Traces {
    Traces {
        messages: vec![(place(TEXT).unwrap(), MessageId::new(7).unwrap())],
        ..Traces::default()
    }
}

/// The list of the connection: oneself, the staff, and whoever is in a voice
/// channel one sees; the comings, goings and statuses of the others say nothing.
#[test]
fn a_visitor_hears_of_the_staff_and_of_the_voice_alone() {
    let mut roster = roster();
    let (_, mut inbox) = enter(&mut roster, 1, Status::Online);
    let _admin = enter(&mut roster, 2, Status::Away);
    let _moderator = enter(&mut roster, 5, Status::DoNotDisturb);
    assert_eq!(drain(&mut inbox).len(), 2);
    let (serial, _queue) = enter(&mut roster, 3, Status::Online);
    for status in [Status::Away, Status::Invisible, Status::Online] {
        roster.set_status(id(3), serial, status);
    }
    roster.set_seat(id(3), place(RESERVED));
    roster.set_seat(id(3), None);
    assert!(roster.disconnect(id(3), DisconnectReason::Kicked));
    assert!(drain(&mut inbox).is_empty());
    let known: Vec<(u64, Status)> = roster
        .users_for(id(1))
        .iter()
        .map(|user| (user.user_id.get(), user.status))
        .collect();
    let expected = [
        (1, Status::Online),
        (2, Status::Away),
        (5, Status::DoNotDisturb),
    ];
    assert_eq!(known, expected);
    assert_eq!(roster.users_for(id(2)).len(), 3);
}

/// In voice, one status for all, whatever the real one, and one role; the
/// move to a channel that one does not see is a departure.
#[test]
fn in_voice_everyone_is_online_to_a_visitor() {
    for status in [Status::Online, Status::Away, Status::Invisible] {
        let mut roster = roster();
        let (_, mut inbox) = enter(&mut roster, 1, Status::Online);
        let (serial, _queue) = enter(&mut roster, 3, status);
        roster.set_seat(id(3), place(OPEN));
        let shown = in_voice(3, Rank::Member);
        assert_eq!(drain(&mut inbox), [connected(shown.clone())], "{status:?}");
        assert!(roster.users_for(id(1)).contains(&shown));
        assert_eq!(roster.status_seen(id(3), id(1)), Some(Status::Online));
        assert!(roster.company_of(id(1)).meets(id(3)).in_voice);
        for other in [Status::DoNotDisturb, Status::Invisible, Status::Away] {
            roster.set_status(id(3), serial, other);
        }
        assert!(drain(&mut inbox).is_empty());
        roster.set_seat(id(3), place(RESERVED));
        assert_eq!(drain(&mut inbox), [gone(3)]);
        assert_eq!(roster.company_of(id(1)).meets(id(3)), Met::NOWHERE);
        roster.set_seat(id(3), place(OPEN));
        drain(&mut inbox);
        assert!(roster.leave(id(3), serial), "cut short, still seated");
        assert_eq!(drain(&mut inbox), [gone(3)]);
    }
}

/// A session that no longer listens is announced gone to those alone who saw
/// it.
#[test]
fn a_session_cut_short_is_told_to_those_who_saw_it() {
    for (seat, expected) in [(OPEN, vec![gone(3)]), (RESERVED, Vec::new())] {
        let mut roster = roster();
        let (_, mut inbox) = enter(&mut roster, 1, Status::Online);
        let (_, mut admin) = enter(&mut roster, 2, Status::Online);
        let (_, queue) = enter(&mut roster, 3, Status::Away);
        roster.set_seat(id(3), place(seat));
        drain(&mut inbox);
        drain(&mut admin);
        drop(queue);
        let to = ServerMessage::UserDisconnected { user_id: id(9) };
        roster.send_to(id(3), to);
        assert_eq!(drain(&mut inbox), expected);
        assert_eq!(drain(&mut admin), [gone(3)]);
    }
}

/// How user 3 is there when something changes.
#[derive(Debug, Clone, Copy)]
enum There {
    Present,
    Absent,
    Invisible,
}

/// What the visitor is told when user 3 has these roles, then is a member
/// again, and can be read in these places.
fn told_of(there: There, rank: Rank, traces: &Traces) -> [Vec<ServerMessage>; 2] {
    let mut roster = roster();
    let (_, mut inbox) = enter(&mut roster, 1, Status::Online);
    let _queue = match there {
        There::Present => Some(enter(&mut roster, 3, Status::Away)),
        There::Invisible => Some(enter(&mut roster, 3, Status::Invisible)),
        There::Absent => None,
    };
    assert!(drain(&mut inbox).is_empty());
    let mut number = 1;
    [&[(3, rank)][..], &[]].map(|changed| {
        number += 1;
        let table = table_of(number, &ranks(changed), layout(OwnSettings::default()));
        roster.follow(read_in(table, traces.clone()));
        drain(&mut inbox)
    })
}

/// A moderator named is known at once, with their status if they are there;
/// removed, they are a stranger again. Away or invisible, word for word the
/// same.
#[test]
fn a_moderator_named_then_removed_is_known_then_not() {
    for rank in [MODERATOR, Rank::Admin] {
        let named = roles(3, Acquaintance::Known, rank);
        let shown = OnlineUser {
            status: Status::Away,
            standing: standing_of(rank),
            ..user(3)
        };
        let nowhere = Traces::default();
        let present = told_of(There::Present, rank, &nowhere);
        let expected = [vec![connected(shown), named.clone()], vec![gone(3)]];
        assert_eq!(present, expected);
        let absent = told_of(There::Absent, rank, &nowhere);
        assert_eq!(absent, [vec![named], Vec::new()]);
        assert_eq!(told_of(There::Invisible, rank, &nowhere), absent);
    }
}

/// F602, F617: the role shown by an author whom a visitor reads is told to them,
/// alone, so that their messages change color; the same whether the author is
/// there, away or invisible. The role of someone they do not read is not.
#[test]
fn the_shown_role_of_an_author_follows_wherever_they_are() {
    let rank = Rank::With(ServerRight::ManageGifs);
    let correspondent = Traces {
        correspondents: [id(1)].into(),
        ..Traces::default()
    };
    for traces in [in_text(), correspondent] {
        let expected = [rank, Rank::Member].map(|rank| {
            let told = roles(3, Acquaintance::Named, rank);
            vec![told]
        });
        for there in [There::Present, There::Absent, There::Invisible] {
            assert_eq!(told_of(there, rank, &traces), expected, "{there:?}");
        }
    }
    let hidden = Traces {
        messages: vec![(place(RESERVED).unwrap(), MessageId::new(7).unwrap())],
        correspondents: [id(4)].into(),
    };
    for traces in [Traces::default(), hidden] {
        for there in [There::Present, There::Absent, There::Invisible] {
            let told = told_of(there, rank, &traces);
            assert!(told.iter().all(Vec::is_empty), "{there:?}");
        }
    }
}

/// A voice channel closed to the visitor takes its people away, open again it
/// brings them back; whoever sees the members is told of the channel alone.
#[test]
fn a_channel_closed_takes_its_people_away() {
    let mut roster = roster();
    let (_, mut inbox) = enter(&mut roster, 1, Status::Online);
    let (_, _queue) = enter(&mut roster, 3, Status::Invisible);
    roster.set_seat(id(3), place(OPEN));
    drain(&mut inbox);
    roster.follow(table_of(2, &START, layout(fixtures::reserved())));
    let told = drain(&mut inbox);
    assert!(matches!(told[0], ServerMessage::LayoutChanged { .. }));
    assert_eq!(told[1..], [gone(3)]);
    roster.follow(table_of(3, &START, layout(OwnSettings::default())));
    let told = drain(&mut inbox);
    assert_eq!(told[1..], [connected(in_voice(3, Rank::Member))]);
}

/// Moved into a reserved channel, a visitor knows its people before anything is
/// told of it, and no longer once out.
#[test]
fn a_guest_knows_the_people_of_the_channel_they_are_moved_to() {
    let mut roster = roster();
    let (_, mut inbox) = enter(&mut roster, 1, Status::Online);
    let (_, _queue) = enter(&mut roster, 3, Status::Away);
    roster.set_seat(id(3), place(RESERVED));
    let reserved = place(RESERVED).unwrap();
    roster.set_guest(id(1), GuestChange::Enter(reserved));
    let shown = connected(in_voice(3, Rank::Member));
    assert_eq!(drain(&mut inbox), [shown]);
    roster.set_guest(id(1), GuestChange::Leave(reserved));
    let told = drain(&mut inbox);
    assert!(matches!(told[0], ServerMessage::LayoutChanged { .. }));
    assert_eq!(told[1..], [gone(3)]);
}

/// A new nickname or picture goes to a visitor for whoever they know, and for
/// nobody else; connected, away or invisible, the same.
#[test]
fn a_new_name_or_picture_goes_to_those_who_know_them() {
    let revisions = ProfileRevisions::default();
    let nickname = Nickname::new("robert").unwrap();
    for there in [None, Some(Status::Online), Some(Status::Invisible)] {
        for (traces, heard) in [(Traces::default(), false), (in_text(), true)] {
            let mut roster = roster();
            let (_, mut inbox) = enter(&mut roster, 1, Status::Online);
            let _queue = there.map(|status| enter(&mut roster, 3, status));
            roster.rename(Rename {
                user_id: id(3),
                nickname: nickname.clone(),
                by: Ownership::Own,
                revision: revisions.next(),
                traces: traces.clone(),
            });
            let avatar = AvatarId::new("p1").unwrap();
            roster.change_avatar(AvatarChange {
                user_id: id(3),
                update: AvatarUpdate::Set(avatar.clone()),
                revision: revisions.next(),
                traces,
            });
            let renamed = ProfileEvent::NicknameChanged {
                user_id: id(3),
                nickname: nickname.clone(),
            };
            let changed = ProfileEvent::AvatarChanged {
                user_id: id(3),
                avatar: Some(avatar),
            };
            let expected = [renamed, changed].map(ServerMessage::Profile);
            let expected = if heard { &expected[..] } else { &[] };
            assert_eq!(drain(&mut inbox), expected, "{there:?}");
        }
    }
}

/// X207: the number of members is told to whoever sees them.
#[test]
fn the_number_of_members_is_not_told_to_a_visitor() {
    let mut roster = roster();
    let (_, mut visitor) = enter(&mut roster, 1, Status::Online);
    let (_, mut member) = enter(&mut roster, 3, Status::Online);
    for count in [5, 6] {
        roster.announce_members(MemberCount::new(count).unwrap(), id(9));
    }
    assert!(drain(&mut visitor).is_empty());
    assert_eq!(drain(&mut member).len(), 1);
}
