//! Forms of a conversation: participants, direct message, group, update
//! and page.

use serde_json::{Value, json};

use super::{accepts, rejects, user};
use crate::*;

fn channel(id: u64) -> ChannelId {
    ChannelId::new(id).unwrap()
}

fn participant(id: u64, joined_at: i64) -> Participant {
    Participant {
        user_id: user(id),
        nickname: Nickname::new(format!("m{id}")).unwrap(),
        avatar: None,
        joined_at: Timestamp(joined_at),
        seen: None,
    }
}

fn participants(count: u64) -> Vec<Participant> {
    (1..=count).map(|id| participant(id, 100)).collect()
}

fn unread(place: u64) -> UnreadCount {
    UnreadCount {
        channel_id: channel(place),
        count: 2,
        mentions: 0,
        everyone_mentions: 0,
        replies: 1,
    }
}

fn message(place: u64) -> ChatMessage {
    ChatMessage {
        id: MessageId::new(9).unwrap(),
        channel_id: channel(place),
        author_id: user(1),
        author_nickname: Nickname::new("m1").unwrap(),
        author_avatar: None,
        author_role: RoleId::new(4).unwrap(),
        content: MessageContent::text(MessageBody::new("salut").unwrap()),
        created_at: Timestamp(300),
        edited_at: None,
        mentions: MentionSet::default(),
        reply: None,
        pin: PinState::Unpinned,
        link_preview: None,
    }
}

/// A group of `count` participants managed by the first, in channel 40.
pub(super) fn group(count: u64) -> ConversationParts {
    ConversationParts {
        channel_id: channel(40),
        kind: ConversationKind::Group,
        name: Some(ConversationName::new("Raid").unwrap()),
        manager: Some(user(1)),
        participants: Participants::new(participants(count)).unwrap(),
        state: ConversationState::Open,
        created_at: Timestamp(100),
        activity_at: Timestamp(300),
        last_message: Some(message(40)),
        unread: unread(40),
    }
}

/// The direct message between members 1 and 2, in channel 41.
pub(super) fn direct() -> ConversationParts {
    ConversationParts {
        channel_id: channel(41),
        kind: ConversationKind::Direct,
        name: None,
        manager: None,
        participants: Participants::new(participants(2)).unwrap(),
        state: ConversationState::ReadOnly,
        created_at: Timestamp(100),
        activity_at: Timestamp(100),
        last_message: None,
        unread: unread(41),
    }
}

#[test]
fn participants_bounds() {
    assert!(Participants::new(Vec::new()).is_err());
    assert!(Participants::new(participants(1)).is_ok());
    assert!(Participants::new(participants(10)).is_ok());
    assert!(Participants::new(participants(11)).is_err());
    assert_eq!(
        Participants::new(vec![participant(1, 1), participant(1, 2)]),
        Err(ValidationError::Duplicate {
            field: "participants"
        })
    );
    assert!(rejects::<Participants>(json!([])));
    assert!(accepts::<Participants>(json!(participants(10))));
    assert!(rejects::<Participants>(json!(participants(11))));
    let entry = json!({"user_id": 1, "nickname": "m1", "avatar": null, "joined_at": 5,
        "seen": 9});
    assert!(accepts::<Participant>(entry.clone()));
    for field in ["avatar", "seen", "joined_at"] {
        let mut without = entry.clone();
        without.as_object_mut().unwrap().remove(field);
        assert!(rejects::<Participant>(without), "{field}");
    }
}

fn inconsistent(parts: ConversationParts, field: &'static str) {
    let json = serde_json::to_value(&parts).unwrap();
    assert_eq!(
        Conversation::new(parts),
        Err(ValidationError::Inconsistent { field })
    );
    assert!(rejects::<Conversation>(json), "{field}");
}

#[test]
fn valid_conversations_are_accepted() {
    for parts in [group(1), group(10), direct()] {
        let conversation = Conversation::new(parts.clone()).unwrap();
        assert_eq!(conversation.parts(), &parts);
        let json = serde_json::to_value(&conversation).unwrap();
        assert_eq!(
            serde_json::from_value::<Conversation>(json).unwrap(),
            conversation
        );
    }
    let mut unnamed = group(3);
    unnamed.name = None;
    assert!(Conversation::new(unnamed).is_ok());
}

#[test]
fn direct_message_forms() {
    let mut named = direct();
    named.name = Some(ConversationName::new("x").unwrap());
    inconsistent(named, "name");
    let mut managed = direct();
    managed.manager = Some(user(1));
    inconsistent(managed, "manager");
    for count in [1, 3] {
        let mut crowded = direct();
        crowded.participants = Participants::new(participants(count)).unwrap();
        inconsistent(crowded, "participants");
    }
}

#[test]
fn group_forms() {
    let mut unmanaged = group(3);
    unmanaged.manager = None;
    inconsistent(unmanaged, "manager");
    let mut outsider = group(3);
    outsider.manager = Some(user(9));
    inconsistent(outsider, "manager");
    let mut read_only = group(3);
    read_only.state = ConversationState::ReadOnly;
    inconsistent(read_only, "state");
    let mut refused = group(3);
    refused.state = ConversationState::Refused;
    inconsistent(refused, "state");
    let mut unsorted = group(3);
    unsorted.participants =
        Participants::new(vec![participant(1, 200), participant(2, 100)]).unwrap();
    inconsistent(unsorted, "participants");
    let mut same_time = group(3);
    same_time.participants =
        Participants::new(vec![participant(2, 100), participant(1, 100)]).unwrap();
    inconsistent(same_time, "participants");
}

#[test]
fn last_message_and_unread_belong_to_the_conversation() {
    let mut elsewhere = group(2);
    elsewhere.last_message = Some(message(2));
    inconsistent(elsewhere, "last_message");
    let mut unread_elsewhere = group(2);
    unread_elsewhere.unread = unread(2);
    inconsistent(unread_elsewhere, "unread");
}

#[test]
fn conversations_have_no_everyone_mention() {
    let mut shouted = group(2);
    if let Some(last) = shouted.last_message.as_mut() {
        last.mentions = MentionSet::Everyone;
    }
    inconsistent(shouted, "last_message");
    let mut counted = group(2);
    counted.unread.everyone_mentions = 1;
    inconsistent(counted, "unread");
}

#[test]
fn nullable_conversation_fields_are_required() {
    let json = serde_json::to_value(Conversation::new(direct()).unwrap()).unwrap();
    for field in ["name", "manager", "last_message"] {
        assert_eq!(json[field], Value::Null, "{field}");
        let mut without = json.clone();
        without.as_object_mut().unwrap().remove(field);
        assert!(rejects::<Conversation>(without), "{field}");
    }
}

fn update(parts: &ConversationParts, change: ConversationChange) -> ConversationUpdateParts {
    ConversationUpdateParts {
        channel_id: parts.channel_id,
        name: parts.name.clone(),
        manager: parts.manager,
        participants: parts.participants.clone(),
        state: parts.state,
        change,
    }
}

#[test]
fn update_forms() {
    let change = ConversationChange::Renamed;
    assert!(ConversationUpdate::new(update(&group(4), change)).is_ok());
    let state = ConversationChange::StateChanged;
    assert!(ConversationUpdate::new(update(&direct(), state)).is_ok());
    let mut orphan = update(&group(4), change);
    orphan.manager = None;
    assert_eq!(
        ConversationUpdate::new(orphan.clone()),
        Err(ValidationError::Inconsistent { field: "name" })
    );
    assert!(rejects::<ConversationUpdate>(
        serde_json::to_value(&orphan).unwrap()
    ));
    let mut outsider = update(&group(4), change);
    outsider.manager = Some(user(9));
    assert!(ConversationUpdate::new(outsider).is_err());
    let mut read_only = update(&group(4), change);
    read_only.state = ConversationState::ReadOnly;
    assert!(ConversationUpdate::new(read_only).is_err());
}

#[test]
fn update_changes_fit_the_conversation() {
    let member = user(3);
    let group_only = [
        ConversationChange::Joined { user_id: member },
        ConversationChange::Left { user_id: member },
        ConversationChange::Removed { user_id: member },
        ConversationChange::Renamed,
        ConversationChange::ManagerChanged,
    ];
    for change in group_only {
        assert!(ConversationUpdate::new(update(&group(4), change)).is_ok());
        misfit(update(&direct(), change));
    }
    misfit(update(&group(4), ConversationChange::StateChanged));
}

fn misfit(parts: ConversationUpdateParts) {
    let json = serde_json::to_value(&parts).unwrap();
    assert_eq!(
        ConversationUpdate::new(parts),
        Err(ValidationError::Inconsistent { field: "change" })
    );
    assert!(rejects::<ConversationUpdate>(json));
}

#[test]
fn change_shapes() {
    let pairs = [
        (
            ConversationChange::Joined { user_id: user(3) },
            json!({"kind": "joined", "user_id": 3}),
        ),
        (
            ConversationChange::Left { user_id: user(3) },
            json!({"kind": "left", "user_id": 3}),
        ),
        (
            ConversationChange::Removed { user_id: user(3) },
            json!({"kind": "removed", "user_id": 3}),
        ),
        (ConversationChange::Renamed, json!({"kind": "renamed"})),
        (
            ConversationChange::ManagerChanged,
            json!({"kind": "manager_changed"}),
        ),
        (
            ConversationChange::StateChanged,
            json!({"kind": "state_changed"}),
        ),
    ];
    for (change, expected) in pairs {
        assert_eq!(serde_json::to_value(change).unwrap(), expected);
        assert_eq!(
            serde_json::from_value::<ConversationChange>(expected).unwrap(),
            change
        );
    }
    assert!(rejects::<ConversationChange>(json!({"kind": "joined"})));
}

/// `count` conversations of decreasing activity, each in its own channel.
fn page(count: u64) -> Vec<Conversation> {
    (1..=count)
        .map(|index| {
            let mut parts = direct();
            let place = 100 + index;
            parts.channel_id = channel(place);
            parts.unread = unread(place);
            parts.activity_at = Timestamp(1_000 - index as i64);
            Conversation::new(parts).unwrap()
        })
        .collect()
}

#[test]
fn conversation_list_bounds() {
    assert!(ConversationList::new(Vec::new()).is_ok());
    assert!(ConversationList::new(page(50)).is_ok());
    assert!(ConversationList::new(page(51)).is_err());
    let mut twice = page(1);
    twice.push(twice[0].clone());
    assert_eq!(
        ConversationList::new(twice),
        Err(ValidationError::Duplicate {
            field: "conversations"
        })
    );
    let mut reversed = page(2);
    reversed.reverse();
    assert_eq!(
        ConversationList::new(reversed.clone()),
        Err(ValidationError::Inconsistent {
            field: "conversations"
        })
    );
    let mut tied = page(2);
    let first = tied[0].parts().activity_at;
    let mut second = tied[1].clone().into_parts();
    second.activity_at = first;
    tied[1] = Conversation::new(second).unwrap();
    assert!(ConversationList::new(tied.clone()).is_ok());
    assert!(accepts::<ConversationList>(json!(tied)));
    assert!(accepts::<ConversationList>(json!(page(50))));
    assert!(rejects::<ConversationList>(json!(page(51))));
    assert!(rejects::<ConversationList>(json!(reversed)));
}

#[test]
fn cursor_shape() {
    let cursor = ConversationCursor {
        activity_at: Timestamp(1_000),
        channel_id: channel(4),
    };
    let expected = json!({"activity_at": 1000, "channel_id": 4});
    assert_eq!(serde_json::to_value(cursor).unwrap(), expected);
    assert_eq!(
        serde_json::from_value::<ConversationCursor>(expected).unwrap(),
        cursor
    );
    assert!(rejects::<ConversationCursor>(json!({"activity_at": 1000})));
}
