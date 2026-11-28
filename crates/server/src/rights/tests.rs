use disvoice_protocol::{
    CategoryId, CategoryInfo, CategoryName, ChannelInfo, ChannelKind, ChannelName, Position,
};

use super::*;

const PUBLIC: ChannelPolicy = ChannelPolicy {
    audience: ChannelAudience::Everyone,
    history: HistoryMode::SinceJoin,
};
const RESERVED: ChannelPolicy = ChannelPolicy {
    audience: ChannelAudience::Admins,
    history: HistoryMode::SinceJoin,
};

const EVERYONE: [Action; 4] = [
    Action::UseVoice(PUBLIC),
    Action::Chat(PUBLIC),
    Action::EditMessage(Ownership::Own),
    Action::DeleteMessage(Ownership::Own),
];
const ADMIN_ONLY: [Action; 8] = [
    Action::UseVoice(RESERVED),
    Action::Chat(RESERVED),
    Action::ManageChannels,
    Action::Moderate,
    Action::ManageRoles,
    Action::ManageServer,
    Action::ManageConfig,
    Action::DeleteMessage(Ownership::Others),
];

fn id(value: u64) -> MessageId {
    MessageId::new(value).unwrap()
}

fn viewer(role: Role, floor: u64) -> Viewer {
    Viewer {
        role,
        history_floor: HistoryFloor::new(floor),
    }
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
    assert!(authorize_on_message(Role::Member, alice, alice, Action::EditMessage).is_ok());
    assert!(authorize_on_message(Role::Member, alice, bob, Action::EditMessage).is_err());
    assert!(authorize_on_message(Role::Member, alice, bob, Action::DeleteMessage).is_err());
    assert!(authorize_on_message(Role::Admin, alice, bob, Action::DeleteMessage).is_ok());
    assert!(authorize_on_message(Role::Admin, alice, bob, Action::EditMessage).is_err());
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
    // Le plancher s'applique aussi aux admins.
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
    };
    let layout = Layout {
        categories: Vec::new(),
        channels: vec![
            channel(1, ChannelAudience::Everyone),
            channel(2, ChannelAudience::Admins),
            channel(3, ChannelAudience::Everyone),
        ],
    };
    let ids = |role| -> Vec<u64> {
        visible_channels(role, &layout)
            .into_iter()
            .map(ChannelId::get)
            .collect()
    };
    assert_eq!(ids(Role::Member), [1, 3]);
    assert_eq!(ids(Role::Admin), [1, 2, 3]);
    assert_eq!(visible_layout(Role::Admin, &layout), layout);
}

/// Une catégorie qui ne contient que des canaux cachés disparaît aussi ;
/// une catégorie vide reste visible.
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
    };
    let layout = Layout {
        categories: vec![category(1), category(2), category(3)],
        channels: vec![
            channel(1, 1, ChannelAudience::Admins),
            channel(2, 2, ChannelAudience::Admins),
            channel(3, 2, ChannelAudience::Everyone),
        ],
    };
    let shown: Vec<u64> = visible_layout(Role::Member, &layout)
        .categories
        .iter()
        .map(|category| category.id.get())
        .collect();
    assert_eq!(shown, [2, 3]);
}
