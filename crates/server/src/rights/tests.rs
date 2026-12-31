use disvoice_protocol::{
    CategoryId, CategoryInfo, CategoryName, ChannelInfo, ChannelKind, ChannelName, ErrorCode,
    Position, SharePolicy,
};

use super::voice::guest_seat;
use super::*;
use crate::server_info::Layout;

const PUBLIC: ChannelPolicy = ChannelPolicy {
    audience: ChannelAudience::Everyone,
    history: HistoryMode::SinceJoin,
    place: Place::Layout,
};
const RESERVED: ChannelPolicy = ChannelPolicy {
    audience: ChannelAudience::Admins,
    history: HistoryMode::SinceJoin,
    place: Place::Layout,
};

const EVERYONE: [Action; 6] = [
    Action::UseVoice(PUBLIC),
    Action::Chat(PUBLIC),
    Action::EditMessage(Ownership::Own),
    Action::DeleteMessage(Ownership::Own),
    Action::SendVideo(SharePolicy::Everyone),
    Action::StopVideo(Ownership::Own),
];
const ADMIN_ONLY: [Action; 17] = [
    Action::UseVoice(RESERVED),
    Action::Chat(RESERVED),
    Action::ManageChannels,
    Action::Moderate,
    Action::ManageRoles,
    Action::ManageServer,
    Action::ManageConfig,
    Action::DeleteMessage(Ownership::Others),
    Action::ModerateVoice(Ownership::Others),
    Action::SendVideo(SharePolicy::Admins),
    Action::SpeakWithPriority,
    Action::StopVideo(Ownership::Others),
    Action::MentionEveryone,
    Action::ClearReaction,
    Action::Pin,
    Action::ManageStorage,
    Action::ModerateProfile,
];
const NOBODY: [Action; 4] = [
    Action::EditMessage(Ownership::Others),
    Action::GuestChat,
    Action::ModerateVoice(Ownership::Own),
    Action::SendVideo(SharePolicy::Nobody),
];

fn id(value: u64) -> MessageId {
    MessageId::new(value).unwrap()
}

fn viewer(role: Role, floor: u64) -> Viewer {
    Viewer::new(role, HistoryFloor::new(floor))
}

#[test]
fn roles_table() {
    for action in EVERYONE {
        assert!(is_allowed(Role::Member, action), "{action:?}");
        assert!(is_allowed(Role::Admin, action), "{action:?}");
    }
    for action in ADMIN_ONLY {
        assert!(!is_allowed(Role::Member, action), "{action:?}");
        assert!(is_allowed(Role::Admin, action), "{action:?}");
    }
    for action in NOBODY {
        assert!(!is_allowed(Role::Member, action), "{action:?}");
        assert!(!is_allowed(Role::Admin, action), "{action:?}");
    }
}

/// F108 to F111, F119, F124: refusal as `forbidden`, never as `not_found`.
#[test]
fn voice_and_share_refusals_are_forbidden() {
    for action in [
        Action::ModerateVoice(Ownership::Others),
        Action::SendVideo(SharePolicy::Admins),
        Action::StopVideo(Ownership::Others),
        Action::GuestChat,
    ] {
        let denied = authorize(Role::Member, action).unwrap_err();
        assert_eq!(ErrorCode::from(denied), ErrorCode::Forbidden, "{action:?}");
    }
}

/// F110: a member moved into a reserved channel sees this channel and its
/// voice, not its chat; an admin is never invited.
#[test]
fn guest_sees_the_voice_of_a_reserved_channel_but_not_its_chat() {
    let reserved = ChannelId::new(2).unwrap();
    let other = ChannelId::new(3).unwrap();
    assert_eq!(
        guest_seat(Role::Member, reserved, ChannelAudience::Admins),
        Some(reserved)
    );
    assert_eq!(
        guest_seat(Role::Admin, reserved, ChannelAudience::Admins),
        None
    );
    assert_eq!(
        guest_seat(Role::Member, reserved, ChannelAudience::Everyone),
        None
    );
    let guest = Viewer {
        guest: Some(reserved),
        ..viewer(Role::Member, 0)
    };
    assert!(can_see_voice(guest, reserved, ChannelAudience::Admins));
    assert!(!can_see_voice(guest, other, ChannelAudience::Admins));
    assert!(!can_read_message(guest, RESERVED, id(5)));
    assert!(!can_read_chat(guest, RESERVED));
    assert!(can_read_chat(guest, PUBLIC));
    assert_eq!(chat_action(guest, reserved, RESERVED), Action::GuestChat);
    assert_eq!(chat_action(guest, other, RESERVED), Action::Chat(RESERVED));
    let member = viewer(Role::Member, 0);
    assert_eq!(
        chat_action(member, reserved, RESERVED),
        Action::Chat(RESERVED)
    );
}

#[test]
fn hidden_channel_is_not_found_other_refusals_are_forbidden() {
    for action in [Action::UseVoice(RESERVED), Action::Chat(RESERVED)] {
        let denied = authorize(Role::Member, action).unwrap_err();
        assert_eq!(ErrorCode::from(denied), ErrorCode::NotFound);
    }
    for action in [Action::ManageServer, Action::ManageConfig] {
        let denied = authorize(Role::Member, action).unwrap_err();
        assert_eq!(ErrorCode::from(denied), ErrorCode::Forbidden);
    }
}

/// F210, F217: removing an emoji for everyone and pinning are refused to a
/// member with `forbidden`.
#[test]
fn clearing_reactions_and_pinning_are_forbidden_to_members() {
    for action in [Action::ClearReaction, Action::Pin] {
        let denied = authorize(Role::Member, action).unwrap_err();
        assert_eq!(ErrorCode::from(denied), ErrorCode::Forbidden, "{action:?}");
        assert!(authorize(Role::Admin, action).is_ok());
    }
}

#[test]
fn nobody_edits_the_message_of_another() {
    for role in [Role::Member, Role::Admin] {
        assert!(!is_allowed(role, Action::EditMessage(Ownership::Others)));
    }
}

#[test]
fn message_rights_depend_on_the_author() {
    let alice = UserId::new(1).unwrap();
    let bob = UserId::new(2).unwrap();
    assert_eq!(Ownership::of(alice, alice), Ownership::Own);
    assert_eq!(Ownership::of(alice, bob), Ownership::Others);
    let on = |role, author, action| authorize_on_message((role, alice), PUBLIC, author, action);
    assert!(on(Role::Member, alice, Action::EditMessage).is_ok());
    assert!(on(Role::Member, bob, Action::EditMessage).is_err());
    assert!(on(Role::Member, bob, Action::DeleteMessage).is_err());
    assert!(on(Role::Admin, bob, Action::DeleteMessage).is_ok());
    assert!(on(Role::Admin, bob, Action::EditMessage).is_err());
}

#[test]
fn messages_before_arrival_are_hidden_in_since_join_only() {
    let member = viewer(Role::Member, 10);
    assert!(!can_read_message(member, PUBLIC, id(10)));
    assert!(can_read_message(member, PUBLIC, id(11)));
    let full = ChannelPolicy {
        history: HistoryMode::Full,
        ..PUBLIC
    };
    assert!(can_read_message(member, full, id(1)));
    assert_eq!(readable_floor(member, full), None);
    assert_eq!(readable_floor(member, PUBLIC), Some(HistoryFloor::new(10)));
}

#[test]
fn reserved_messages_reach_admins_only() {
    let full_reserved = ChannelPolicy {
        history: HistoryMode::Full,
        ..RESERVED
    };
    assert!(!can_read_message(
        viewer(Role::Member, 0),
        full_reserved,
        id(5)
    ));
    assert!(can_read_message(
        viewer(Role::Admin, 0),
        full_reserved,
        id(5)
    ));
    // The floor also applies to admins.
    assert!(!can_read_message(viewer(Role::Admin, 9), RESERVED, id(5)));
}

#[test]
fn layout_is_filtered_by_role() {
    let channel = |value: u64, audience| ChannelInfo {
        id: ChannelId::new(value).unwrap(),
        category_id: None,
        name: ChannelName::new(format!("c{value}")).unwrap(),
        kind: ChannelKind::Text,
        position: Position(0),
        history: HistoryMode::SinceJoin,
        audience,
        formatting: disvoice_protocol::ChannelFormatting::Enabled,
        files: disvoice_protocol::FilePolicy::default(),
        keep_files: disvoice_protocol::Retention::default(),
        keep_messages: disvoice_protocol::Retention::default(),
    };
    let layout = Layout {
        categories: Vec::new(),
        channels: vec![
            channel(1, ChannelAudience::Everyone),
            channel(2, ChannelAudience::Admins),
            channel(3, ChannelAudience::Everyone),
        ],
    };
    let ids = |viewer| -> Vec<u64> {
        visible_channels(viewer, &layout)
            .into_iter()
            .map(ChannelId::get)
            .collect()
    };
    assert_eq!(ids(viewer(Role::Member, 0)), [1, 3]);
    assert_eq!(ids(viewer(Role::Admin, 0)), [1, 2, 3]);
    let guest = Viewer {
        guest: ChannelId::new(2).ok(),
        ..viewer(Role::Member, 0)
    };
    assert_eq!(ids(guest), [1, 2, 3]);
    assert_eq!(visible_layout(viewer(Role::Admin, 0), &layout), layout);
}

/// A category that contains only hidden channels disappears too;
/// an empty category stays visible.
#[test]
fn categories_of_hidden_channels_are_hidden() {
    let category = |value: u64| CategoryInfo {
        id: CategoryId::new(value).unwrap(),
        name: CategoryName::new(format!("k{value}")).unwrap(),
        position: Position(0),
    };
    let channel = |value: u64, category: u64, audience| ChannelInfo {
        id: ChannelId::new(value).unwrap(),
        category_id: Some(CategoryId::new(category).unwrap()),
        name: ChannelName::new(format!("c{value}")).unwrap(),
        kind: ChannelKind::Text,
        position: Position(0),
        history: HistoryMode::SinceJoin,
        audience,
        formatting: disvoice_protocol::ChannelFormatting::Enabled,
        files: disvoice_protocol::FilePolicy::default(),
        keep_files: disvoice_protocol::Retention::default(),
        keep_messages: disvoice_protocol::Retention::default(),
    };
    let layout = Layout {
        categories: vec![category(1), category(2), category(3)],
        channels: vec![
            channel(1, 1, ChannelAudience::Admins),
            channel(2, 2, ChannelAudience::Admins),
            channel(3, 2, ChannelAudience::Everyone),
        ],
    };
    let shown: Vec<u64> = visible_layout(viewer(Role::Member, 0), &layout)
        .categories
        .iter()
        .map(|category| category.id.get())
        .collect();
    assert_eq!(shown, [2, 3]);
}

fn quoted(id: u64) -> Reply {
    Reply::Available {
        message_id: MessageId::new(id).unwrap(),
        author_id: UserId::new(1).unwrap(),
        author_nickname: disvoice_protocol::Nickname::new("alice").unwrap(),
        content: disvoice_protocol::QuotedContent::text(
            disvoice_protocol::MessageBody::new("**cité**").unwrap(),
        ),
    }
}

/// F213, F55: the quoted text goes only to whoever can read it; a deleted
/// message stays `unavailable` for everyone.
#[test]
fn a_quote_is_shown_only_to_readers_of_the_quoted_message() {
    let full = ChannelPolicy {
        history: HistoryMode::Full,
        ..PUBLIC
    };
    let newcomer = viewer(Role::Admin, 5);
    let veteran = viewer(Role::Member, 0);
    assert_eq!(quote_for(newcomer, PUBLIC, quoted(5)), Reply::Unavailable);
    assert_eq!(quote_for(newcomer, PUBLIC, quoted(6)), quoted(6));
    assert_eq!(quote_for(veteran, PUBLIC, quoted(5)), quoted(5));
    assert_eq!(quote_for(newcomer, full, quoted(5)), quoted(5));
    assert_eq!(quote_for(veteran, RESERVED, quoted(9)), Reply::Unavailable);
    for reader in [newcomer, veteran] {
        assert_eq!(
            quote_for(reader, full, Reply::Unavailable),
            Reply::Unavailable
        );
    }
}
