//! Status and voice seat of the online sessions, on the pure roster.

use crate::rights::Powers;
use crate::rights::fixtures::{Rank, standing_of};
use disvoice_protocol::{
    ChannelId, DisconnectReason, Nickname, OnlineUser, ProfileEvent, ServerMessage, SpeakingState,
    Status, UserId,
};
use tokio::sync::mpsc;

use super::super::visibility::Presence;
use super::super::{OnlineSession, Roster, ServerFull};
use crate::config::MaxUsers;
use crate::rights::{HistoryFloor, SessionKey};

type Inbox = mpsc::Receiver<ServerMessage>;

fn id(value: u64) -> UserId {
    UserId::new(value).unwrap()
}

fn user(value: u64, status: Status) -> OnlineUser {
    OnlineUser {
        user_id: id(value),
        nickname: Nickname::new(format!("user{value}")).unwrap(),
        standing: standing_of(Rank::Member),
        status,
        avatar: None,
    }
}

fn session(value: u64, status: Status) -> OnlineSession {
    OnlineSession {
        powers: Powers::member(),
        ..OnlineSession::new(user(value, status), HistoryFloor::default())
    }
}

/// Joins `value` with `status` and announces it as the registry does.
fn join(roster: &mut Roster, value: u64, status: Status) -> (u64, Inbox) {
    let (outbox, inbox) = mpsc::channel(16);
    let limit = MaxUsers::new(10).unwrap();
    let joined = roster.join(session(value, status), outbox, limit).unwrap();
    roster.announce_join(id(value), joined.was);
    (joined.serial, inbox)
}

fn drain(inbox: &mut Inbox) -> Vec<ServerMessage> {
    std::iter::from_fn(|| inbox.try_recv().ok()).collect()
}

fn connected(value: u64, status: Status) -> ServerMessage {
    ServerMessage::UserConnected {
        user: user(value, status),
    }
}

fn disconnected(value: u64) -> ServerMessage {
    ServerMessage::UserDisconnected { user_id: id(value) }
}

fn changed(value: u64, status: Status) -> ServerMessage {
    let event = ProfileEvent::StatusChanged {
        user_id: id(value),
        status,
    };
    ServerMessage::Profile(event)
}

/// A session opened invisible is announced to nobody and listed only to
/// itself; another status is announced with it.
#[test]
fn an_invisible_session_is_listed_only_to_itself() {
    let mut roster = Roster::default();
    let (_, mut watcher) = join(&mut roster, 1, Status::Online);
    let (_, _invisible) = join(&mut roster, 2, Status::Invisible);
    assert!(drain(&mut watcher).is_empty());
    assert_eq!(roster.users_for(id(1)), [user(1, Status::Online)]);
    let own = [user(1, Status::Online), user(2, Status::Invisible)];
    assert_eq!(roster.users_for(id(2)), own);
    let (_, _third) = join(&mut roster, 3, Status::DoNotDisturb);
    assert_eq!(drain(&mut watcher), [connected(3, Status::DoNotDisturb)]);
    assert_eq!(roster.status_seen(id(2), id(1)), None);
    assert_eq!(roster.status_seen(id(2), id(2)), Some(Status::Invisible));
    assert_eq!(roster.status_seen(id(3), id(1)), Some(Status::DoNotDisturb));
    assert_eq!(roster.status_seen(id(9), id(1)), None);
}

/// Each change of status outside voice, as a third session sees it; the
/// same status again, or one sent by a replaced session, says nothing.
#[test]
fn status_changes_outside_voice() {
    let mut roster = Roster::default();
    let (_, mut watcher) = join(&mut roster, 1, Status::Online);
    let (serial, _) = join(&mut roster, 2, Status::Online);
    drain(&mut watcher);
    let steps = [
        (Status::Away, Some(changed(2, Status::Away))),
        (Status::Away, None),
        (Status::DoNotDisturb, Some(changed(2, Status::DoNotDisturb))),
        (Status::Invisible, Some(disconnected(2))),
        (Status::Invisible, None),
        (Status::Online, Some(connected(2, Status::Online))),
    ];
    for (status, expected) in steps {
        roster.set_status(id(2), serial, status);
        let expected: Vec<ServerMessage> = expected.into_iter().collect();
        assert_eq!(drain(&mut watcher), expected, "{status:?}");
    }
    roster.set_status(id(2), serial + 100, Status::Invisible);
    assert!(drain(&mut watcher).is_empty());
    assert_eq!(roster.status_seen(id(2), id(1)), Some(Status::Online));
}

/// F171: what is told to those present in a channel reaches these very
/// sessions, as long as they see it: neither the others, nor the newer
/// session of someone whose seat is still that of the old one.
#[test]
fn what_is_told_in_a_channel_reaches_the_sessions_seated_there() {
    let mut roster = super::super::tests::roster();
    let (first, mut present) = join(&mut roster, 1, Status::Online);
    let (_, mut absent) = join(&mut roster, 2, Status::Online);
    let (old, _) = join(&mut roster, 3, Status::Online);
    let (_, mut replaced) = join(&mut roster, 3, Status::Online);
    for inbox in [&mut present, &mut absent, &mut replaced] {
        drain(inbox);
    }
    let seated = [(1, first), (3, old)].map(|(user, serial)| SessionKey {
        user: id(user),
        serial,
    });
    let told = |channel| ServerMessage::SpeakingChanged {
        user_id: id(1),
        channel_id: ChannelId::new(channel).unwrap(),
        state: SpeakingState::Speaking,
    };
    for channel in [1, 2] {
        roster.tell_present(ChannelId::new(channel).unwrap(), &seated, &told(channel));
    }
    assert_eq!(drain(&mut present), [told(1)], "channel 2 is reserved");
    assert!(drain(&mut absent).is_empty());
    assert!(drain(&mut replaced).is_empty());
}

/// In voice, an invisible user is seen `online`: they appear when seated
/// and disappear when their seat is freed; their changes of status are
/// those of the status shown.
#[test]
fn an_invisible_user_is_seen_online_in_voice() {
    let mut roster = Roster::default();
    let (_, mut watcher) = join(&mut roster, 1, Status::Online);
    let (serial, mut own) = join(&mut roster, 2, Status::Invisible);
    roster.set_in_voice(id(2), true);
    assert_eq!(drain(&mut watcher), [connected(2, Status::Online)]);
    roster.set_in_voice(id(2), true);
    let steps = [
        (Status::Away, Some(changed(2, Status::Away))),
        (Status::DoNotDisturb, Some(changed(2, Status::DoNotDisturb))),
        (Status::Invisible, Some(changed(2, Status::Online))),
        (Status::Online, None),
        (Status::Invisible, None),
    ];
    for (status, expected) in steps {
        roster.set_status(id(2), serial, status);
        let expected: Vec<ServerMessage> = expected.into_iter().collect();
        assert_eq!(drain(&mut watcher), expected, "{status:?}");
    }
    roster.set_in_voice(id(2), false);
    assert_eq!(drain(&mut watcher), [disconnected(2)]);
    assert!(
        drain(&mut own).is_empty(),
        "a session hears nothing of itself"
    );
}

/// A hidden session leaves, is disconnected or dropped without a word; a
/// shown one is announced gone.
#[test]
fn a_hidden_departure_is_silent() {
    let mut roster = Roster::default();
    let (_, mut watcher) = join(&mut roster, 1, Status::Online);
    let (serial, _) = join(&mut roster, 2, Status::Invisible);
    join(&mut roster, 3, Status::Invisible);
    assert!(roster.leave(id(2), serial));
    assert!(roster.disconnect(
        id(3),
        DisconnectReason::Banned {
            expiry: disvoice_protocol::BanExpiry::Permanent,
        }
    ));
    assert!(drain(&mut watcher).is_empty());
    let (serial, _) = join(&mut roster, 4, Status::Away);
    drain(&mut watcher);
    assert!(roster.leave(id(4), serial));
    assert_eq!(drain(&mut watcher), [disconnected(4)]);
}

/// A replacing session takes the place of the replaced one: what the others
/// saw goes to what they see now, and its voice seat is kept until the
/// replaced session leaves it.
#[test]
fn a_replacing_session_is_announced_from_what_was_seen() {
    let mut roster = Roster::default();
    let (_, mut watcher) = join(&mut roster, 1, Status::Online);
    join(&mut roster, 2, Status::Invisible);
    join(&mut roster, 2, Status::Invisible);
    assert!(drain(&mut watcher).is_empty());
    join(&mut roster, 2, Status::Away);
    assert_eq!(drain(&mut watcher), [connected(2, Status::Away)]);
    join(&mut roster, 2, Status::Invisible);
    assert_eq!(drain(&mut watcher), [disconnected(2)]);
    roster.set_in_voice(id(2), true);
    drain(&mut watcher);
    let (outbox, _inbox) = mpsc::channel(16);
    let joined = roster
        .join(
            session(2, Status::Invisible),
            outbox,
            MaxUsers::new(10).unwrap(),
        )
        .unwrap();
    assert_eq!(joined.was, Presence::Shown(Status::Online));
    roster.announce_join(id(2), joined.was);
    assert!(drain(&mut watcher).is_empty(), "seen the same: nothing");
    roster.set_in_voice(id(2), false);
    assert_eq!(drain(&mut watcher), [disconnected(2)]);
    join(&mut roster, 2, Status::Away);
    assert_eq!(drain(&mut watcher), [connected(2, Status::Away)]);
    join(&mut roster, 2, Status::Away);
    assert!(drain(&mut watcher).is_empty(), "same status shown: nothing");
    join(&mut roster, 2, Status::DoNotDisturb);
    let changed = ServerMessage::Profile(disvoice_protocol::ProfileEvent::StatusChanged {
        user_id: id(2),
        status: Status::DoNotDisturb,
    });
    assert_eq!(drain(&mut watcher), [changed]);
}

/// The maximum number of users counts the invisible sessions (S12).
#[test]
fn invisible_sessions_count_in_the_maximum() {
    let mut roster = Roster::default();
    let limit = MaxUsers::new(1).unwrap();
    let (outbox, _inbox) = mpsc::channel(16);
    roster
        .join(session(1, Status::Invisible), outbox.clone(), limit)
        .unwrap();
    let refused = roster.join(session(2, Status::Online), outbox, limit);
    assert_eq!(refused.unwrap_err(), ServerFull);
}
