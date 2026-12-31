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

/// Every action, and who may do it.
const EVERYONE: [Action; 5] = [
    Action::UseVoice(PUBLIC),
    Action::Chat(PUBLIC),
    Action::EditMessage(Ownership::Own),
    Action::SendVideo(SharePolicy::Everyone),
    Action::Launch(PlaybackPolicy::Everyone),
];
const BY_RIGHT: [(Action, &[ServerRight]); 8] = [
    (Action::ManageChannels, &[ServerRight::ManageChannels]),
    (Action::ClearReaction, &[ServerRight::ModerateMessages]),
    (Action::Pin, &[ServerRight::ModerateMessages]),
    (Action::ModerateVoice, &[ServerRight::ModerateVoice]),
    (Action::SpeakWithPriority, &[ServerRight::ModerateVoice]),
    (Action::ManageBans, &[ServerRight::ManageMembers]),
    (Action::ManageGifs, &[ServerRight::ManageGifs]),
    (
        Action::ListMembers,
        &[ServerRight::ManageMembers, ServerRight::GiveRoles],
    ),
];
const ADMIN_ONLY: [Action; 12] = [
    Action::UseVoice(RESERVED),
    Action::Chat(RESERVED),
    Action::SetChannels,
    Action::ManageRoles,
    Action::ManageServer,
    Action::ManageConfig,
    Action::SendVideo(SharePolicy::Admins),
    Action::Launch(PlaybackPolicy::Admins),
    Action::ControlPlayback,
    Action::MentionEveryone,
    Action::ManageStorage,
    Action::ManagePreviews,
];
const NOBODY: [Action; 4] = [
    Action::EditMessage(Ownership::Others),
    Action::GuestChat,
    Action::SendVideo(SharePolicy::Nobody),
    Action::Launch(PlaybackPolicy::Nobody),
];

fn is_allowed(powers: Powers, action: Action) -> bool {
    decide(powers, action).is_allowed()
}

fn id(value: u64) -> MessageId {
    MessageId::new(value).unwrap()
}

fn viewer(powers: Powers, floor: u64) -> Viewer {
    Viewer::new(powers, HistoryFloor::new(floor))
}

/// F598: each action with no role but everybody's, with that of the members,
/// with each right alone and as an admin.
#[test]
fn rights_table() {
    let ranks = [fixtures::Rank::Visitor, fixtures::Rank::Member];
    let rights = ServerRight::ALL.map(fixtures::Rank::With);
    let admin = Powers::admin();
    for rank in ranks.into_iter().chain(rights) {
        let powers = fixtures::powers(rank);
        for action in EVERYONE {
            assert!(is_allowed(powers, action), "{rank:?} {action:?}");
            assert!(is_allowed(admin, action), "{action:?}");
        }
        for (action, rights) in BY_RIGHT {
            let given = rights.iter().any(|right| powers.has(*right));
            assert_eq!(is_allowed(powers, action), given, "{rank:?} {action:?}");
            assert!(is_allowed(admin, action), "{action:?}");
        }
        for action in ADMIN_ONLY {
            assert!(!is_allowed(powers, action), "{rank:?} {action:?}");
            assert!(is_allowed(admin, action), "{action:?}");
        }
        for action in NOBODY {
            assert!(!is_allowed(powers, action), "{rank:?} {action:?}");
            assert!(!is_allowed(admin, action), "{action:?}");
        }
    }
}

/// Whoever is not known has no right, not even those of everybody.
#[test]
fn nothing_is_open_to_nobody() {
    let by_right = BY_RIGHT.map(|(action, _)| action);
    let all = EVERYONE.into_iter().chain(ADMIN_ONLY).chain(by_right);
    for action in all.filter(|action| *action != Action::EditMessage(Ownership::Own)) {
        assert!(!is_allowed(Powers::NONE, action), "{action:?}");
    }
}

/// The reason comes with the decision: the role that gives the right, or what
/// is missing.
#[test]
fn a_decision_says_why() {
    let moderator = fixtures::Rank::With(ServerRight::ModerateMessages);
    let role = moderator.role().unwrap();
    assert_eq!(
        decide(fixtures::powers(moderator), Action::Pin),
        Decision::Allowed(Why::Role(role))
    );
    assert_eq!(
        decide(Powers::member(), Action::Pin),
        Decision::Denied(WhyNot::Right(ServerRight::ModerateMessages))
    );
    assert_eq!(
        decide(Powers::admin(), Action::Pin),
        Decision::Allowed(Why::Role(fixtures::id(fixtures::ADMIN)))
    );
    assert_eq!(
        decide(Powers::member(), Action::Chat(PUBLIC)),
        Decision::Allowed(Why::Role(fixtures::id(fixtures::EVERYONE)))
    );
    assert_eq!(
        decide(Powers::member(), Action::ManageRoles),
        Decision::Denied(WhyNot::AdminsOnly)
    );
}

/// F108 to F111, F119: refusal as `forbidden`, never as `not_found`.
#[test]
fn voice_and_share_refusals_are_forbidden() {
    for action in [
        Action::ModerateVoice,
        Action::SendVideo(SharePolicy::Admins),
        Action::GuestChat,
    ] {
        let denied = authorize(Powers::member(), action).unwrap_err();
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
        guest_seat(Powers::member(), reserved, ChannelAudience::Admins),
        Some(reserved)
    );
    assert_eq!(
        guest_seat(Powers::admin(), reserved, ChannelAudience::Admins),
        None
    );
    assert_eq!(
        guest_seat(Powers::member(), reserved, ChannelAudience::Everyone),
        None
    );
    let guest = Viewer {
        guest: Some(reserved),
        ..viewer(Powers::member(), 0)
    };
    assert!(can_see_voice(guest, reserved, ChannelAudience::Admins));
    assert!(!can_see_voice(guest, other, ChannelAudience::Admins));
    assert!(!can_read_message(guest, RESERVED, id(5)));
    assert!(!can_read_chat(guest, RESERVED));
    assert!(can_read_chat(guest, PUBLIC));
    assert_eq!(chat_action(guest, reserved, RESERVED), Action::GuestChat);
    assert_eq!(chat_action(guest, other, RESERVED), Action::Chat(RESERVED));
    let member = viewer(Powers::member(), 0);
    assert_eq!(
        chat_action(member, reserved, RESERVED),
        Action::Chat(RESERVED)
    );
}

#[test]
fn hidden_channel_is_not_found_other_refusals_are_forbidden() {
    for action in [Action::UseVoice(RESERVED), Action::Chat(RESERVED)] {
        let denied = authorize(Powers::member(), action).unwrap_err();
        assert_eq!(ErrorCode::from(denied), ErrorCode::NotFound);
    }
    for action in [Action::ManageServer, Action::ManageConfig] {
        let denied = authorize(Powers::member(), action).unwrap_err();
        assert_eq!(ErrorCode::from(denied), ErrorCode::Forbidden);
    }
}

/// F210, F217: removing an emoji for everyone and pinning are refused to a
/// member with `forbidden`.
#[test]
fn clearing_reactions_and_pinning_are_forbidden_to_members() {
    for action in [Action::ClearReaction, Action::Pin] {
        let denied = authorize(Powers::member(), action).unwrap_err();
        assert_eq!(ErrorCode::from(denied), ErrorCode::Forbidden, "{action:?}");
        assert!(authorize(Powers::admin(), action).is_ok());
    }
}

#[test]
fn nobody_edits_the_message_of_another() {
    for powers in [Powers::member(), Powers::admin()] {
        assert!(!is_allowed(powers, Action::EditMessage(Ownership::Others)));
    }
}

#[test]
fn message_rights_depend_on_the_author() {
    let alice = UserId::new(1).unwrap();
    let bob = UserId::new(2).unwrap();
    assert_eq!(Ownership::of(alice, alice), Ownership::Own);
    assert_eq!(Ownership::of(alice, bob), Ownership::Others);
}

/// F34, F598: another's message is deleted by whoever moderates the messages,
/// that of an admin by an admin alone.
#[test]
fn a_message_is_deleted_by_its_author_or_a_moderator() {
    use fixtures::Rank;

    let user = |id| UserId::new(id).unwrap();
    let roles = fixtures::roles_of(&[
        (1, Rank::Member),
        (2, Rank::Admin),
        (3, Rank::With(ServerRight::ModerateMessages)),
    ]);
    let deletes = |by, author| {
        let gesture = Gesture::DeleteMessage;
        authorize_on_message(&roles, (user(by), user(author)), PUBLIC, gesture).is_ok()
    };
    assert!(deletes(1, 1));
    assert!(!deletes(1, 3));
    assert!(deletes(3, 1));
    assert!(!deletes(3, 2), "an admin is protected");
    assert!(deletes(2, 1) && deletes(2, 3));
}

#[test]
fn messages_before_arrival_are_hidden_in_since_join_only() {
    let member = viewer(Powers::member(), 10);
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
        viewer(Powers::member(), 0),
        full_reserved,
        id(5)
    ));
    assert!(can_read_message(
        viewer(Powers::admin(), 0),
        full_reserved,
        id(5)
    ));
    // The floor also applies to admins.
    assert!(!can_read_message(
        viewer(Powers::admin(), 9),
        RESERVED,
        id(5)
    ));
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
    assert_eq!(ids(viewer(Powers::member(), 0)), [1, 3]);
    assert_eq!(ids(viewer(Powers::admin(), 0)), [1, 2, 3]);
    let guest = Viewer {
        guest: ChannelId::new(2).ok(),
        ..viewer(Powers::member(), 0)
    };
    assert_eq!(ids(guest), [1, 2, 3]);
    assert_eq!(visible_layout(viewer(Powers::admin(), 0), &layout), layout);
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
    let shown: Vec<u64> = visible_layout(viewer(Powers::member(), 0), &layout)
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
    let newcomer = viewer(Powers::admin(), 5);
    let veteran = viewer(Powers::member(), 0);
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
