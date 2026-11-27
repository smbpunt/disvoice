use disvoice_protocol::{
    ChannelKind, ChannelName, ChatMessage, MessageBody, Nickname, Position, ServerSnapshot,
    Timestamp, UnreadCount,
};

use super::*;

fn id<M>(value: u64) -> disvoice_protocol::Id<M> {
    disvoice_protocol::Id::new(value).unwrap()
}

fn channel(value: u64) -> ChannelInfo {
    ChannelInfo {
        id: id(value),
        category_id: None,
        name: ChannelName::new(format!("c{value}")).unwrap(),
        kind: ChannelKind::Text,
        position: Position(0),
    }
}

fn user(value: u64, role: Role) -> OnlineUser {
    OnlineUser {
        user_id: id(value),
        nickname: Nickname::new(format!("u{value}")).unwrap(),
        role,
    }
}

fn welcome() -> Welcome {
    Welcome {
        user_id: id(1),
        role: Role::Member,
        server: ServerSnapshot {
            name: ServerName::new("Serveur").unwrap(),
            access: ServerAccess::Public,
            default_bitrate: Bitrate::DEFAULT,
            categories: Vec::new(),
            channels: vec![channel(1), channel(2)],
            users: vec![user(1, Role::Member)],
            voice_states: Vec::new(),
            unread: vec![UnreadCount {
                channel_id: id(2),
                count: 3,
            }],
        },
    }
}

fn message(value: u64, channel: u64, author: u64) -> ChatMessage {
    ChatMessage {
        id: id(value),
        channel_id: id(channel),
        author_id: id(author),
        author_nickname: Nickname::new("auteur").unwrap(),
        body: MessageBody::new("texte").unwrap(),
        created_at: Timestamp(0),
        edited_at: None,
    }
}

#[test]
fn unread_counts_per_channel_and_per_server() {
    let mut state = ServerState::from_welcome(&welcome());
    assert_eq!(state.unread(id(2)), 3);
    state.apply(&ServerMessage::MessageCreated {
        message: message(10, 1, 2),
    });
    state.apply(&ServerMessage::MessageCreated {
        message: message(11, 1, 1),
    });
    assert_eq!(state.unread(id(1)), 1);
    assert_eq!(state.total_unread(), 4);
    state.mark_read(id(1), id(11));
    assert_eq!(state.total_unread(), 3);
    assert_eq!(state.messages(id(1)).len(), 2);
}

#[test]
fn deleted_channel_loses_its_chat() {
    let mut state = ServerState::from_welcome(&welcome());
    state.apply(&ServerMessage::LayoutChanged {
        categories: Vec::new(),
        channels: vec![channel(1)],
    });
    assert_eq!(state.channels(), [channel(1)]);
    assert_eq!(state.total_unread(), 0);
}

#[test]
fn users_roles_and_server_settings_follow_events() {
    let mut state = ServerState::from_welcome(&welcome());
    state.apply(&ServerMessage::UserConnected {
        user: user(2, Role::Member),
    });
    state.apply(&ServerMessage::RoleChanged {
        user_id: id(1),
        role: Role::Admin,
    });
    assert_eq!(state.role(), Role::Admin);
    assert_eq!(state.users(), [user(1, Role::Admin), user(2, Role::Member)]);
    state.apply(&ServerMessage::UserDisconnected { user_id: id(2) });
    assert_eq!(state.users().len(), 1);
    let name = ServerName::new("Nouveau").unwrap();
    state.apply(&ServerMessage::ServerRenamed { name: name.clone() });
    state.apply(&ServerMessage::ServerAccessChanged {
        access: ServerAccess::PasswordProtected,
    });
    assert_eq!(state.name(), &name);
    assert_eq!(state.access(), ServerAccess::PasswordProtected);
}

#[test]
fn history_and_edits_update_loaded_messages() {
    let mut state = ServerState::from_welcome(&welcome());
    let page = HistoryPage {
        messages: vec![message(5, 1, 2), message(4, 1, 2)],
        state: disvoice_protocol::HistoryState::Complete,
    };
    state.add_history(id(1), &page);
    assert_eq!(state.oldest_loaded(id(1)), Some(id(4)));
    assert!(state.history_complete(id(1)));
    let mut edited = message(5, 1, 2);
    edited.edited_at = Some(Timestamp(7));
    state.apply(&ServerMessage::MessageEdited {
        message: edited.clone(),
    });
    state.apply(&ServerMessage::MessageDeleted {
        channel_id: id(1),
        message_id: id(4),
    });
    assert_eq!(state.messages(id(1)), [&edited]);
    assert_eq!(state.unread(id(1)), 0);
}
