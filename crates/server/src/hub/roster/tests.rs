use crate::rights::fixtures::{Rank, powers, roles_told, standing_of, standings_told};
use disvoice_protocol::{
    ChannelAudience, ChannelId, ChannelInfo, ChannelKind, ChannelName, HistoryMode, MessageId,
    Nickname, Position,
};

use super::*;
use crate::rights::{Powers, table_of as table};
use crate::server_info::Layout;

pub(super) fn user(id: u64) -> OnlineUser {
    OnlineUser {
        user_id: UserId::new(id).unwrap(),
        nickname: Nickname::new(format!("user{id}")).unwrap(),
        standing: standing_of(Rank::Member),
        status: disvoice_protocol::Status::Online,
        avatar: None,
    }
}

pub(super) fn session(id: u64, rank: Rank, floor: u64) -> OnlineSession {
    let standing = standing_of(rank);
    let user = OnlineUser {
        standing,
        ..user(id)
    };
    OnlineSession {
        powers: powers(rank),
        ..OnlineSession::new(user, HistoryFloor::new(floor))
    }
}

fn member(id: u64) -> OnlineSession {
    session(id, Rank::Member, 0)
}

fn channel(id: u64, audience: ChannelAudience) -> ChannelInfo {
    ChannelInfo {
        id: ChannelId::new(id).unwrap(),
        category_id: None,
        name: ChannelName::new(format!("c{id}")).unwrap(),
        kind: ChannelKind::Text,
        position: Position(0),
        history: HistoryMode::SinceJoin,
        audience,
        formatting: disvoice_protocol::ChannelFormatting::Enabled,
        files: disvoice_protocol::FilePolicy::default(),
        keep_files: disvoice_protocol::Retention::default(),
        keep_messages: disvoice_protocol::Retention::default(),
    }
}

/// Channel 1 public, channel 2 reserved to admins.
fn layout() -> Layout {
    Layout {
        categories: Vec::new(),
        channels: vec![
            channel(1, ChannelAudience::Everyone),
            channel(2, ChannelAudience::Admins),
        ],
    }
}

pub(super) fn roster() -> Roster {
    let mut roster = Roster::default();
    let everyone = [
        (1, Rank::Member),
        (2, Rank::Admin),
        (3, Rank::Member),
        (4, Rank::Member),
    ];
    roster.follow(table(1, &everyone, layout()));
    roster
}

pub(super) fn limit(value: u32) -> MaxUsers {
    MaxUsers::new(value).unwrap()
}

pub(super) fn drain(receiver: &mut mpsc::Receiver<ServerMessage>) -> Vec<ServerMessage> {
    std::iter::from_fn(|| receiver.try_recv().ok()).collect()
}

#[test]
fn full_roster_refuses_new_identities_but_accepts_replacement() {
    let mut roster = roster();
    let (tx, _rx) = mpsc::channel(1);
    roster.join(member(1), tx.clone(), limit(1)).unwrap();
    assert_eq!(
        roster.join(member(2), tx.clone(), limit(1)).unwrap_err(),
        ServerFull
    );
    let replaced = roster.join(member(1), tx, limit(1)).unwrap();
    assert!(replaced.replaced.is_some());
}

#[test]
fn stale_leave_is_ignored() {
    let mut roster = roster();
    let (tx, _rx) = mpsc::channel(1);
    let old = roster.join(member(1), tx.clone(), limit(5)).unwrap();
    let new = roster.join(member(1), tx, limit(5)).unwrap();
    assert!(!roster.leave(user(1).user_id, old.serial));
    assert!(roster.leave(user(1).user_id, new.serial));
    assert!(roster.users_for(user(2).user_id).is_empty());
}

#[test]
fn disconnect_warns_the_target_and_announces_its_departure() {
    let mut roster = roster();
    let (target_tx, mut target_rx) = mpsc::channel(8);
    let (other_tx, mut other_rx) = mpsc::channel(8);
    roster.join(member(1), target_tx, limit(5)).unwrap();
    roster.join(member(2), other_tx, limit(5)).unwrap();
    let reason = DisconnectReason::Kicked;
    assert!(roster.disconnect(user(1).user_id, reason));
    assert!(!roster.disconnect(user(1).user_id, reason));
    assert_eq!(
        target_rx.try_recv().unwrap(),
        ServerMessage::Disconnected { reason }
    );
    let gone = ServerMessage::UserDisconnected {
        user_id: user(1).user_id,
    };
    assert_eq!(other_rx.try_recv().unwrap(), gone);
    assert_eq!(roster.users_for(user(2).user_id), vec![user(2)]);
}

#[test]
fn send_to_reaches_only_the_target() {
    let mut roster = roster();
    let (first_tx, mut first_rx) = mpsc::channel(8);
    let (second_tx, mut second_rx) = mpsc::channel(8);
    roster.join(member(1), first_tx, limit(5)).unwrap();
    roster.join(member(2), second_tx, limit(5)).unwrap();
    let message = ServerMessage::UserDisconnected {
        user_id: user(9).user_id,
    };
    roster.send_to(user(1).user_id, message.clone());
    assert_eq!(first_rx.try_recv().unwrap(), message);
    assert!(second_rx.try_recv().is_err());
}

#[test]
fn slow_session_is_dropped_and_its_departure_announced() {
    let mut roster = roster();
    let (slow_tx, _slow_rx) = mpsc::channel(1);
    let (fast_tx, mut fast_rx) = mpsc::channel(8);
    roster.join(member(1), slow_tx, limit(5)).unwrap();
    roster.join(member(2), fast_tx, limit(5)).unwrap();
    let message = ServerMessage::UserDisconnected {
        user_id: user(9).user_id,
    };
    roster.broadcast(None, &message);
    roster.broadcast(None, &message);
    assert_eq!(roster.users_for(user(2).user_id), vec![user(2)]);
    let gone = ServerMessage::UserDisconnected {
        user_id: user(1).user_id,
    };
    assert_eq!(drain(&mut fast_rx), [message.clone(), message, gone]);
}

/// Filtered broadcast: a member receives nothing from a reserved channel, nor a
/// message predating their arrival.
#[test]
fn scoped_broadcasts_follow_each_session_rights() {
    let mut roster = roster();
    let (member_tx, mut member_rx) = mpsc::channel(8);
    let (admin_tx, mut admin_rx) = mpsc::channel(8);
    roster
        .join(session(1, Rank::Member, 10), member_tx, limit(5))
        .unwrap();
    roster
        .join(session(2, Rank::Admin, 10), admin_tx, limit(5))
        .unwrap();
    let (public, reserved) = (ChannelId::new(1).unwrap(), ChannelId::new(2).unwrap());
    let event = |channel_id| ServerMessage::MessageDeleted {
        channel_id,
        message_id: MessageId::new(11).unwrap(),
    };
    roster.broadcast_to(Scope::Channel(reserved), &event(reserved));
    let old = Scope::Message {
        channel: public,
        id: MessageId::new(10).unwrap(),
    };
    roster.broadcast_to(old, &event(public));
    let recent = Scope::Message {
        channel: public,
        id: MessageId::new(11).unwrap(),
    };
    roster.broadcast_to(recent, &event(public));
    assert_eq!(drain(&mut member_rx), [event(public)]);
    assert_eq!(drain(&mut admin_rx), [event(reserved), event(public)]);
}

/// Each session receives the layout it sees, and the registry follows
/// the changes of policy and role.
#[test]
fn layout_is_published_per_session_and_roles_follow() {
    let mut roster = roster();
    let (member_tx, mut member_rx) = mpsc::channel(8);
    let (admin_tx, mut admin_rx) = mpsc::channel(8);
    roster.join(member(1), member_tx, limit(5)).unwrap();
    roster
        .join(session(2, Rank::Admin, 0), admin_tx, limit(5))
        .unwrap();
    let roles = [(1, Rank::Member), (2, Rank::Admin)];
    let renamed = || {
        let mut layout = layout();
        layout.channels[0].name = ChannelName::new("renamed").unwrap();
        layout
    };
    roster.follow(table(2, &roles, renamed()));
    let shown = |channels: Vec<ChannelInfo>| ServerMessage::LayoutChanged {
        categories: Vec::new(),
        channels,
    };
    let public = renamed().channels[0].clone();
    assert_eq!(drain(&mut member_rx), [shown(vec![public])]);
    assert_eq!(drain(&mut admin_rx), [shown(renamed().channels)]);
    let reserved = ChannelId::new(2).unwrap();
    let event = ServerMessage::MessageDeleted {
        channel_id: reserved,
        message_id: MessageId::new(1).unwrap(),
    };
    let promoted = [(1, Rank::Admin), (2, Rank::Admin)];
    roster.follow(table(3, &promoted, renamed()));
    roster.broadcast_to(Scope::Channel(reserved), &event);
    let changed = standings_told(&promoted[..1]);
    let mine = roles_told(&promoted, 1);
    assert_eq!(drain(&mut member_rx), [mine, changed, event]);
    assert_eq!(roster.sessions()[0].viewer().powers, Powers::admin());
}

/// F110: the guest of a reserved channel receives its voice, not its chat; when
/// losing their invitation, they receive the layout without the channel.
#[test]
fn guest_receives_the_voice_of_its_channel_and_loses_it_on_leaving() {
    let mut roster = roster();
    let (member_tx, mut member_rx) = mpsc::channel(8);
    roster.join(member(1), member_tx, limit(5)).unwrap();
    let reserved = ChannelId::new(2).unwrap();
    let voice = ServerMessage::VoiceLeft {
        user_id: user(3).user_id,
        channel_id: reserved,
        reason: disvoice_protocol::VoiceLeaveReason::Left,
    };
    let chat = Scope::Message {
        channel: reserved,
        id: MessageId::new(5).unwrap(),
    };
    roster.set_guest(user(1).user_id, GuestChange::Enter(reserved));
    roster.broadcast_to(Scope::Channel(reserved), &voice);
    roster.broadcast_to(chat, &voice);
    assert_eq!(drain(&mut member_rx), std::slice::from_ref(&voice));
    // An invitation end from another channel removes nothing.
    let other = ChannelId::new(1).unwrap();
    roster.set_guest(user(1).user_id, GuestChange::Leave(other));
    assert!(drain(&mut member_rx).is_empty());
    roster.set_guest(user(1).user_id, GuestChange::Leave(reserved));
    let without = ServerMessage::LayoutChanged {
        categories: Vec::new(),
        channels: vec![channel(1, ChannelAudience::Everyone)],
    };
    assert_eq!(drain(&mut member_rx), [without]);
    roster.broadcast_to(Scope::Channel(reserved), &voice);
    assert!(drain(&mut member_rx).is_empty());
}

/// F213, F55: a broadcast reply goes out with the quoted text to whoever can
/// read the quoted message, `unavailable` to a reader who arrived after it;
/// nothing to whoever does not read the reply.
#[test]
fn chat_broadcasts_choose_the_quote_for_each_reader() {
    let mut roster = roster();
    let (veteran_tx, mut veteran_rx) = mpsc::channel(8);
    let (newcomer_tx, mut newcomer_rx) = mpsc::channel(8);
    let (late_tx, mut late_rx) = mpsc::channel(8);
    roster.join(member(1), veteran_tx, limit(5)).unwrap();
    roster
        .join(session(2, Rank::Member, 5), newcomer_tx, limit(5))
        .unwrap();
    roster
        .join(session(3, Rank::Admin, 9), late_tx, limit(5))
        .unwrap();
    let quoted = disvoice_protocol::Reply::Available {
        message_id: MessageId::new(4).unwrap(),
        author_id: user(1).user_id,
        author_nickname: user(1).nickname,
        content: disvoice_protocol::QuotedContent::text(
            disvoice_protocol::MessageBody::new("cité").unwrap(),
        ),
    };
    let reply = disvoice_protocol::ChatMessage {
        id: MessageId::new(8).unwrap(),
        channel_id: ChannelId::new(1).unwrap(),
        author_id: user(1).user_id,
        author_role: disvoice_protocol::RoleId::new(4).unwrap(),
        author_nickname: user(1).nickname,
        author_avatar: None,
        content: disvoice_protocol::MessageContent::text(
            disvoice_protocol::MessageBody::new("réponse").unwrap(),
        ),
        created_at: disvoice_protocol::Timestamp(0),
        edited_at: None,
        mentions: disvoice_protocol::MentionSet::none(),
        reply: Some(quoted),
        pin: disvoice_protocol::PinState::Unpinned,
        link_preview: None,
    };
    roster.broadcast_chat(ChatEvent::Created, &reply);
    let created = ServerMessage::MessageCreated {
        message: reply.clone(),
    };
    assert_eq!(drain(&mut veteran_rx), [created]);
    let hidden = disvoice_protocol::ChatMessage {
        reply: Some(disvoice_protocol::Reply::Unavailable),
        ..reply.clone()
    };
    roster.broadcast_chat(ChatEvent::Edited, &reply);
    let created = ServerMessage::MessageCreated {
        message: hidden.clone(),
    };
    let edited = ServerMessage::MessageEdited { message: hidden };
    assert_eq!(drain(&mut newcomer_rx), [created, edited]);
    assert!(drain(&mut late_rx).is_empty());
}
