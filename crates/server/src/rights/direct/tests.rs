//! Tests of the rights in a conversation.

use disvoice_protocol::{ChannelAction, ErrorCode};

use super::*;
use crate::rights::fixtures::{Rank, roles_of};
use crate::rights::{Denied, Gesture, authorize_in, authorize_on_message};

fn user(id: u64) -> UserId {
    UserId::new(id).unwrap()
}

fn id(value: u64) -> MessageId {
    MessageId::new(value).unwrap()
}

fn seat(user_id: u64, floor: u64, listing: Listing) -> Seat {
    Seat {
        user: user(user_id),
        floor: HistoryFloor::new(floor),
        listing,
    }
}

/// F330: a participant reaches the conversation from their floor; a
/// non-participant, admin or not, does not reach it at all.
#[test]
fn only_participants_reach_a_conversation() {
    let policy = policy(Some(seat(1, 4, Listing::Hidden))).unwrap();
    assert_eq!(policy.place, Place::Conversation(HistoryFloor::new(4)));
    for role in [Powers::member(), Powers::admin()] {
        let viewer = crate::rights::Viewer::new(role);
        assert!(!crate::rights::can_read_message(viewer, policy, id(4)));
        assert!(crate::rights::can_read_message(viewer, policy, id(5)));
    }
    assert_eq!(super::policy(None), None);
    // An access to a channel does not count: a direct message is read from its
    // own floor.
    let late = crate::rights::Viewer::new(Powers::member());
    let direct = super::policy(Some(seat(1, 0, Listing::Shown))).unwrap();
    let direct = direct.reached(Some(HistoryFloor::new(100)));
    assert!(crate::rights::can_read_message(late, direct, id(1)));
}

/// F316: a participant uses the chat, whatever the lists of the channels say
/// of their roles, and even without any.
#[test]
fn a_participant_needs_no_list() {
    let policy = policy(Some(seat(1, 0, Listing::Shown))).unwrap();
    let place = disvoice_protocol::ChannelId::new(9).unwrap();
    for powers in [Powers::NONE, Powers::member(), Powers::admin()] {
        let viewer = crate::rights::Viewer::new(powers);
        assert!(crate::rights::authorize_chat(viewer, place, policy).is_ok());
        assert!(crate::rights::authorize_files(viewer, place, policy).is_ok());
    }
}

/// F316, F326: an admin participant has no more right than a member;
/// every participant pins and sends files.
#[test]
fn the_role_gives_nothing_in_a_conversation() {
    let policy = policy(Some(seat(1, 0, Listing::Shown))).unwrap();
    for role in [Powers::member(), Powers::admin()] {
        let refused = |action| {
            matches!(authorize_in(role, policy, action),
                Err(denied @ Denied { .. }) if ErrorCode::from(denied) == ErrorCode::Forbidden)
        };
        assert!(refused(Action::EditMessage(Ownership::Others)));
        assert!(refused(Action::ClearReaction));
        assert!(refused(policy.action(ChannelAction::MentionEveryone)));
        assert!(authorize_in(role, policy, Action::Pin).is_ok());
        for action in [ChannelAction::SendFiles, ChannelAction::View] {
            let action = policy.action(action);
            assert!(authorize_in(role, policy, action).is_ok());
        }
    }
    // In a channel, the role still decides.
    let channel = ChannelPolicy::default();
    let roles = roles_of(&[(1, Rank::Member), (2, Rank::Admin)]);
    for gesture in [Gesture::DeleteMessage, Gesture::RemovePreview] {
        let on = |by, author, place| {
            let allowed = authorize_on_message(&roles, (user(by), user(author)), place, gesture);
            allowed.map_err(ErrorCode::from)
        };
        assert_eq!(on(2, 1, policy), Err(ErrorCode::Forbidden), "{gesture:?}");
        assert_eq!(on(1, 1, policy), Ok(()), "{gesture:?}");
        assert_eq!(on(2, 1, channel), Ok(()), "{gesture:?}");
    }
    assert!(authorize_in(Powers::admin(), channel, Action::Pin).is_ok());
    assert!(authorize_in(Powers::member(), channel, Action::Pin).is_err());
}

/// F322, F325: hidden participants receive nothing; a participant
/// receives only what is above their floor (F320).
#[test]
fn hidden_participants_and_old_messages_reach_nobody() {
    assert!(receives(seat(1, 0, Listing::Shown), None));
    assert!(receives(seat(1, 3, Listing::Shown), Some(id(4))));
    assert!(!receives(seat(1, 3, Listing::Shown), Some(id(3))));
    assert!(!receives(seat(1, 0, Listing::Hidden), Some(id(4))));
    assert!(!receives(seat(1, 0, Listing::Hidden), None));
    let seats = [seat(1, 0, Listing::Hidden), seat(2, 5, Listing::Shown)];
    assert!(can_read(&seats, user(1), id(1)));
    assert!(!can_read(&seats, user(2), id(5)));
    assert!(can_read(&seats, user(2), id(6)));
    assert!(!can_read(&seats, user(3), id(6)));
}

/// F322, F325: a group without any message is pending for all but its
/// creator, whatever they hid; once written to, the stored listing counts;
/// a direct message is never pending.
#[test]
fn an_empty_group_is_pending_for_all_but_its_creator() {
    let group = |written| Shelf {
        kind: ConversationKind::Group,
        written,
        manager: Some(user(1)),
    };
    assert_eq!(listing(user(2), true, group(false)), Listing::Pending);
    assert_eq!(listing(user(2), false, group(false)), Listing::Pending);
    assert_eq!(listing(user(1), false, group(false)), Listing::Shown);
    assert_eq!(listing(user(1), true, group(false)), Listing::Hidden);
    assert_eq!(listing(user(2), true, group(true)), Listing::Hidden);
    assert_eq!(listing(user(2), false, group(true)), Listing::Shown);
    let direct = Shelf {
        kind: ConversationKind::Direct,
        written: false,
        manager: None,
    };
    assert_eq!(listing(user(2), true, direct), Listing::Hidden);
}

/// F322, F330: a pending group does not exist for that participant, like
/// an unknown identifier, and nothing of it reaches them.
#[test]
fn a_pending_group_does_not_exist_for_its_participant() {
    assert_eq!(policy(Some(seat(2, 0, Listing::Pending))), None);
    assert!(!receives(seat(2, 0, Listing::Pending), None));
    assert!(!receives(seat(2, 0, Listing::Pending), Some(id(1))));
}

/// F315: nobody writes to themselves.
#[test]
fn nobody_opens_a_direct_message_with_themselves() {
    assert!(can_open_direct(user(1), user(2)));
    assert!(!can_open_direct(user(1), user(1)));
    assert!(can_create_group(user(1), &[user(2), user(3)]));
    assert!(!can_create_group(user(1), &[user(2), user(1)]));
}

fn member(id: u64) -> (UserId, Powers) {
    (user(id), Powers::member())
}

/// F603: whoever does not see the members no longer manages their own group,
/// but leaves it.
#[test]
fn a_visitor_leaves_a_group_and_manages_none() {
    let group = (ConversationKind::Group, Some(user(1)));
    let visitor = (user(1), Powers::NONE);
    for action in [
        GroupAction::Add,
        GroupAction::Remove(user(2)),
        GroupAction::Rename,
    ] {
        let refused = authorize_group(visitor, group, action);
        assert_eq!(refused, Err(GroupRefusal::Forbidden), "{action:?}");
    }
    assert_eq!(authorize_group(visitor, group, GroupAction::Leave), Ok(()));
}

/// F318, F319: only the manager adds, removes and renames; everyone
/// leaves a group; a direct message is neither managed nor left.
#[test]
fn only_the_manager_manages_a_group() {
    let group = (ConversationKind::Group, Some(user(1)));
    let actions = [
        GroupAction::Add,
        GroupAction::Remove(user(2)),
        GroupAction::Rename,
    ];
    for action in actions {
        assert_eq!(authorize_group(member(1), group, action), Ok(()));
        let refused = authorize_group(member(2), group, action);
        assert_eq!(refused, Err(GroupRefusal::Forbidden), "{action:?}");
    }
    for caller in [member(1), member(2)] {
        assert_eq!(authorize_group(caller, group, GroupAction::Leave), Ok(()));
    }
    let oneself = authorize_group(member(1), group, GroupAction::Remove(user(1)));
    assert_eq!(oneself, Err(GroupRefusal::InvalidState));
    let direct = (ConversationKind::Direct, None);
    for action in actions {
        let refused = authorize_group(member(1), direct, action);
        assert_eq!(refused, Err(GroupRefusal::NotFound), "{action:?}");
    }
    let leave = authorize_group(member(1), direct, GroupAction::Leave);
    assert_eq!(leave, Err(GroupRefusal::InvalidState));
}

/// F320, F328: a reading under the floor of the reader is not shown.
#[test]
fn a_reading_under_the_floor_is_not_shown() {
    let participant = |seen: Option<u64>| Participant {
        user_id: user(1),
        nickname: disvoice_protocol::Nickname::new("alice").unwrap(),
        avatar: None,
        joined_at: disvoice_protocol::Timestamp(0),
        seen: seen.map(id),
    };
    let all = vec![
        participant(Some(4)),
        participant(Some(5)),
        participant(None),
    ];
    let seen: Vec<Option<MessageId>> = seen_from(HistoryFloor::new(4), all)
        .into_iter()
        .map(|participant| participant.seen)
        .collect();
    assert_eq!(seen, [None, Some(id(5)), None]);
}
