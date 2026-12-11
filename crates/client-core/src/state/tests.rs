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
        history: HistoryMode::default(),
        audience: ChannelAudience::default(),
        formatting: disvoice_protocol::ChannelFormatting::Enabled,
        files: disvoice_protocol::FilePolicy::default(),
        keep_files: disvoice_protocol::Retention::default(),
        keep_messages: disvoice_protocol::Retention::default(),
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
            share_max_bitrate: disvoice_protocol::VideoBitrate::DEFAULT,
            file_limits: disvoice_protocol::FileLimits::default(),
            gif_library: disvoice_protocol::GifLibraryState::default(),
            storage_alert: disvoice_protocol::StorageAlert::None,
            shares: Vec::new(),
            name: ServerName::new("Serveur").unwrap(),
            access: ServerAccess::Public,
            default_bitrate: Bitrate::DEFAULT,
            categories: Vec::new(),
            channels: vec![channel(1), channel(2)],
            users: vec![user(1, Role::Member)],
            voice_states: Vec::new(),
            unread: vec![UnreadCount {
                mentions: 0,
                channel_id: id(2),
                count: 3,
                everyone_mentions: 0,
                replies: 0,
            }],
        },
        file_token: disvoice_protocol::FileToken::from_bytes([7; 32]),
    }
}

fn message(value: u64, channel: u64, author: u64) -> ChatMessage {
    ChatMessage {
        mentions: disvoice_protocol::MentionSet::none(),
        id: id(value),
        channel_id: id(channel),
        author_id: id(author),
        author_nickname: Nickname::new("auteur").unwrap(),
        content: disvoice_protocol::MessageContent::text(MessageBody::new("texte").unwrap()),
        created_at: Timestamp(0),
        edited_at: None,
        pin: disvoice_protocol::PinState::Unpinned,
        reply: None,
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
    let bitrate = Bitrate::from_kbps(96).unwrap();
    state.apply(&ServerMessage::DefaultBitrateChanged { bitrate });
    assert_eq!(state.default_bitrate(), bitrate);
}

#[test]
fn history_and_edits_update_loaded_messages() {
    let mut state = ServerState::from_welcome(&welcome());
    let page = HistoryPage {
        messages: vec![message(5, 1, 2), message(4, 1, 2)],
        older: disvoice_protocol::HistoryState::Complete,
        newer: disvoice_protocol::HistoryState::Complete,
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

fn voice_channel(value: u64, kbps: u32) -> ChannelInfo {
    ChannelInfo {
        kind: ChannelKind::Voice {
            share: disvoice_protocol::SharePolicy::Everyone,
            bitrate: Bitrate::from_kbps(kbps).unwrap(),
        },
        ..channel(value)
    }
}

/// Channels 1 (text), 2 (voice 64) and 3 (voice 96); user 5 is
/// in channel 3.
fn voice_welcome() -> Welcome {
    let mut welcome = welcome();
    welcome.server.channels = vec![channel(1), voice_channel(2, 64), voice_channel(3, 96)];
    welcome.server.voice_states = vec![disvoice_protocol::VoiceState {
        server_mute: disvoice_protocol::ServerMute::Unmuted,
        user_id: id(5),
        channel_id: id(3),
        self_voice: disvoice_protocol::SelfVoice::Open,
    }];
    welcome
}

fn joined(user: u64, channel: u64) -> ServerMessage {
    ServerMessage::VoiceJoined {
        server_mute: disvoice_protocol::ServerMute::Unmuted,
        user_id: id(user),
        channel_id: id(channel),
        self_voice: disvoice_protocol::SelfVoice::Open,
        reason: disvoice_protocol::VoiceJoinReason::Joined,
    }
}

#[test]
fn voice_presence_comes_from_welcome_then_events() {
    let mut state = ServerState::from_welcome(&voice_welcome());
    assert_eq!(state.voice_participants(id(3)), [id(5)]);
    state.apply(&joined(1, 3));
    assert_eq!(state.voice_participants(id(3)), [id(1), id(5)]);
    state.apply(&ServerMessage::UserDisconnected { user_id: id(5) });
    state.apply(&ServerMessage::VoiceLeft {
        user_id: id(1),
        channel_id: id(3),
        reason: disvoice_protocol::VoiceLeaveReason::Left,
    });
    assert!(state.voice_participants(id(3)).is_empty());
    assert_eq!(state.voice_channel_of(id(1)), None);
}

#[test]
fn active_bitrate_follows_channel_and_layout() {
    let mut state = ServerState::from_welcome(&voice_welcome());
    assert_eq!(state.active_bitrate(), None);
    assert_eq!(state.channel_bitrate(id(1)), None);
    state.apply(&joined(1, 3));
    assert_eq!(state.active_bitrate().map(Bitrate::kbps), Some(96));
    state.apply(&ServerMessage::LayoutChanged {
        categories: Vec::new(),
        channels: vec![channel(1), voice_channel(2, 64), voice_channel(3, 48)],
    });
    assert_eq!(state.active_bitrate().map(Bitrate::kbps), Some(48));
    // Channel deleted: we are no longer in it.
    state.apply(&ServerMessage::LayoutChanged {
        categories: Vec::new(),
        channels: vec![channel(1)],
    });
    assert_eq!(state.active_voice_channel(), None);
}

#[test]
fn speaking_state_is_tracked() {
    let mut state = ServerState::from_welcome(&voice_welcome());
    let changed = |state| ServerMessage::SpeakingChanged {
        user_id: id(5),
        channel_id: id(3),
        state,
    };
    state.apply(&changed(disvoice_protocol::SpeakingState::Speaking));
    assert!(state.is_speaking(id(5)));
    state.apply(&changed(disvoice_protocol::SpeakingState::Silent));
    assert!(!state.is_speaking(id(5)));
    state.apply(&changed(disvoice_protocol::SpeakingState::Speaking));
    state.apply(&joined(5, 2));
    assert!(!state.is_speaking(id(5)));
}

/// `view_refreshed` replaces the whole state: channels, unread messages, presences and
/// role (read from the user list).
#[test]
fn view_refreshed_replaces_the_whole_state() {
    let mut state = ServerState::from_welcome(&welcome());
    state.apply(&ServerMessage::MessageCreated {
        message: message(10, 1, 2),
    });
    let reserved = ChannelInfo {
        audience: ChannelAudience::Admins,
        history: HistoryMode::Full,
        ..channel(3)
    };
    let mut server = welcome().server;
    server.channels = vec![channel(1), reserved];
    server.users = vec![user(1, Role::Admin)];
    server.unread = vec![UnreadCount {
        mentions: 0,
        channel_id: id(3),
        count: 2,
        everyone_mentions: 0,
        replies: 0,
    }];
    server.voice_states = vec![disvoice_protocol::VoiceState {
        server_mute: disvoice_protocol::ServerMute::Unmuted,
        user_id: id(1),
        channel_id: id(3),
        self_voice: disvoice_protocol::SelfVoice::Open,
    }];
    state.apply(&ServerMessage::ViewRefreshed { server });
    assert_eq!(state.role(), Role::Admin);
    assert_eq!(state.unread(id(1)), 0);
    assert_eq!(state.total_unread(), 2);
    assert_eq!(state.channel_audience(id(3)), Some(ChannelAudience::Admins));
    assert_eq!(state.channel_history(id(3)), Some(HistoryMode::Full));
    assert_eq!(state.active_voice_channel(), Some(id(3)));
    assert!(state.messages(id(1)).is_empty());
}

/// V1.2: cuts, announced shares, bitrate ceiling and unread
/// mentions follow the server messages.
#[test]
fn mutes_shares_and_mentions_follow_the_server() {
    use disvoice_protocol::{
        MentionSet, ServerMute, ShareAudio, ShareInfo, ShareSource, ShareStopReason, VideoBitrate,
    };
    let mut state = ServerState::from_welcome(&welcome());
    let channel = state.channels()[0].id;
    let other = id(2);
    state.apply(&ServerMessage::ServerMuteChanged {
        user_id: other,
        state: ServerMute::Muted,
    });
    assert!(state.is_server_muted(other));
    let share = ShareInfo {
        user_id: other,
        channel_id: channel,
        source: ShareSource::Window,
        audio: ShareAudio::Silent,
    };
    state.apply(&ServerMessage::ShareStarted { share });
    assert_eq!(state.shares(), [share]);
    state.apply(&ServerMessage::ShareStopped {
        user_id: other,
        channel_id: channel,
        reason: ShareStopReason::Stopped,
    });
    assert!(state.shares().is_empty());
    let max_bitrate = VideoBitrate::from_kbps(4000).unwrap();
    state.apply(&ServerMessage::ShareBitrateChanged { max_bitrate });
    assert_eq!(state.share_max_bitrate(), max_bitrate);
    let before = state.unread_mentions(channel);
    let mut mentioned = message(90, channel.get(), 2);
    mentioned.mentions = MentionSet::Everyone;
    state.apply(&ServerMessage::MessageCreated { message: mentioned });
    assert_eq!(state.unread_mentions(channel), before + 1);
    state.mark_read(channel, id(90));
    assert_eq!(state.unread_mentions(channel), 0);
}

/// F140: the microphone/headset state comes from the snapshot, from `voice_joined` and
/// from `self_voice_changed`; it is forgotten on leaving voice.
#[test]
fn self_voice_follows_presence() {
    use disvoice_protocol::{SelfVoice, VoiceJoinReason, VoiceLeaveReason};
    let mut welcome = voice_welcome();
    welcome.server.voice_states[0].self_voice = SelfVoice::Muted;
    let mut state = ServerState::from_welcome(&welcome);
    assert_eq!(state.self_voice(id(5)), Some(SelfVoice::Muted));
    assert_eq!(state.self_voice(id(1)), None);
    state.apply(&ServerMessage::VoiceJoined {
        user_id: id(1),
        channel_id: id(3),
        server_mute: disvoice_protocol::ServerMute::Unmuted,
        self_voice: SelfVoice::Deafened,
        reason: VoiceJoinReason::Moved,
    });
    assert_eq!(state.self_voice(id(1)), Some(SelfVoice::Deafened));
    let changed = |user, state| ServerMessage::SelfVoiceChanged {
        user_id: id(user),
        channel_id: id(3),
        state,
    };
    state.apply(&changed(1, SelfVoice::Open));
    assert_eq!(state.self_voice(id(1)), Some(SelfVoice::Open));
    // Outside voice, a change is ignored.
    state.apply(&changed(9, SelfVoice::Muted));
    assert_eq!(state.self_voice(id(9)), None);
    state.apply(&ServerMessage::VoiceLeft {
        user_id: id(1),
        channel_id: id(3),
        reason: VoiceLeaveReason::Kicked,
    });
    assert_eq!(state.self_voice(id(1)), None);
}

/// F152: `@nickname` and `@all` mentions counted apart, from
/// the snapshot then live; the badges keep their total.
#[test]
fn personal_and_everyone_mentions_are_counted_apart() {
    use disvoice_protocol::{MentionSet, MentionedUsers};
    let mut welcome = welcome();
    welcome.server.unread = vec![UnreadCount {
        channel_id: id(2),
        count: 4,
        mentions: 1,
        everyone_mentions: 2,
        replies: 0,
    }];
    let mut state = ServerState::from_welcome(&welcome);
    let channel = id(2);
    assert_eq!(state.unread_personal_mentions(channel), 1);
    assert_eq!(state.unread_everyone_mentions(channel), 2);
    assert_eq!(state.unread_mentions(channel), 3);
    let mut personal = message(90, 2, 2);
    personal.mentions = MentionSet::Users {
        users: MentionedUsers::new(vec![id(1)]).unwrap(),
    };
    let mut loud = message(91, 2, 2);
    loud.mentions = MentionSet::Everyone;
    state.apply(&ServerMessage::MessageCreated {
        message: personal.clone(),
    });
    state.apply(&ServerMessage::MessageCreated { message: loud });
    assert_eq!(state.unread_personal_mentions(channel), 2);
    assert_eq!(state.unread_everyone_mentions(channel), 3);
    assert_eq!(state.total_unread_mentions(), 5);
    // Edited by an admin into `@all`, the message changes counter.
    personal.mentions = MentionSet::Everyone;
    state.apply(&ServerMessage::MessageEdited { message: personal });
    assert_eq!(state.unread_personal_mentions(channel), 1);
    assert_eq!(state.unread_everyone_mentions(channel), 4);
    state.mark_read(channel, id(91));
    assert_eq!(state.unread_mentions(channel), 0);
}
