//! Tools for the profile tests (T102): nickname, profile of a member and
//! number of members, on raw sessions.

#![allow(dead_code)]

use std::net::SocketAddr;

use disvoice_protocol::{
    ClientMessage, ErrorCode, LinkHandle, LinkSite, MemberCount, MessageBody, Nickname,
    OutgoingContent, Profile, ProfileEvent, ProfileLink, ProfileLinks, ProfileModeration,
    ProfileRequest, SelfVoice, ServerMessage, Status, Tagline, UploadIds, UserId, VoiceLeaveReason,
};

use crate::common::Client;
use crate::files_common::Session;
use crate::raw_common::{Raw, Received};

/// One text channel open to everyone.
pub const GENERAL: &str = "[[channels]]\nname = \"général\"\ntype = \"text\"";

/// The text channel, then a voice channel.
pub const WITH_VOICE: &str = "[[channels]]\nname = \"général\"\ntype = \"text\"\n\
                              [[channels]]\nname = \"salon\"\ntype = \"voice\"";

/// The text channel, then two voice channels.
pub const TWO_VOICES: &str = "[[channels]]\nname = \"général\"\ntype = \"text\"\n\
                              [[channels]]\nname = \"salon\"\ntype = \"voice\"\n\
                              [[channels]]\nname = \"jeux\"\ntype = \"voice\"";

/// Nickname of the tests.
pub fn nickname(text: &str) -> Nickname {
    Nickname::new(text).unwrap()
}

/// `set_nickname` request.
pub fn set_nickname(user_id: UserId, text: &str) -> ClientMessage {
    ClientMessage::Profile(ProfileRequest::SetNickname {
        user_id,
        nickname: nickname(text),
    })
}

/// `set_nickname`; the answer and the messages received before it.
pub async fn rename(
    session: &mut Session,
    user_id: UserId,
    text: &str,
) -> (Result<(), ErrorCode>, Vec<ServerMessage>) {
    session.ask(set_nickname(user_id, text)).await
}

/// `set_nickname` of the session's own user.
pub async fn rename_self(
    session: &mut Session,
    text: &str,
) -> (Result<(), ErrorCode>, Vec<ServerMessage>) {
    let user_id = session.user_id;
    rename(session, user_id, text).await
}

/// The profile carried by `profile`, if it is one.
fn profile_in(message: &ServerMessage) -> Option<Profile> {
    match message {
        ServerMessage::Profile(ProfileEvent::Profile { profile, .. }) => Some(profile.clone()),
        _ => None,
    }
}

/// `fetch_profile`: the profile, or the refusal. The answer may come before
/// or after the `ack`.
pub async fn fetch_profile(session: &mut Session, user_id: UserId) -> Result<Profile, ErrorCode> {
    let request = ClientMessage::Profile(ProfileRequest::FetchProfile { user_id });
    let (answer, before) = session.ask(request).await;
    answer?;
    if let Some(profile) = before.iter().find_map(profile_in) {
        return Ok(profile);
    }
    let message = session.wait_for(|m| profile_in(m).is_some()).await;
    Ok(profile_in(&message).expect("profile"))
}

/// `nickname_changed` of `user_id` to `text`?
pub fn is_renamed(message: &ServerMessage, user_id: UserId, text: &str) -> bool {
    matches!(
        message,
        ServerMessage::Profile(ProfileEvent::NicknameChanged { user_id: id, nickname })
            if *id == user_id && nickname.as_str() == text
    )
}

/// Any `nickname_changed`?
pub fn is_any_rename(message: &ServerMessage) -> bool {
    matches!(
        message,
        ServerMessage::Profile(ProfileEvent::NicknameChanged { .. })
    )
}

/// `profile_moderated` (`nickname_changed`)?
pub fn is_moderated(message: &ServerMessage) -> bool {
    matches!(
        message,
        ServerMessage::Profile(ProfileEvent::ProfileModerated {
            action: ProfileModeration::NicknameChanged
        })
    )
}

/// The number of members told to someone who sees them (F314, X207).
pub fn known(count: Option<MemberCount>) -> u64 {
    count.expect("told to whoever sees the members").get()
}

/// The number carried by `member_count_changed`, if it is one.
pub fn member_count_in(message: &ServerMessage) -> Option<MemberCount> {
    match message {
        ServerMessage::Profile(ProfileEvent::MemberCountChanged { count }) => Some(*count),
        _ => None,
    }
}

/// Sends a text message in the first channel and returns, for each of
/// `observers`, what it received up to that message: a fence that shows
/// what was (or was not) broadcast before.
pub async fn fence(actor: &mut Session, observers: &mut [&mut Session]) -> Vec<Vec<ServerMessage>> {
    let channel = actor.server.channels[0].id;
    actor.send(channel, Some("clôture"), &[]).await.unwrap();
    let mut seen = Vec::new();
    for observer in observers.iter_mut() {
        let mut received = Vec::new();
        loop {
            let message = observer.next().await;
            let last = matches!(message, ServerMessage::MessageCreated { .. });
            received.push(message);
            if last {
                break;
            }
        }
        seen.push(received);
    }
    seen
}

/// Sends a message with this text, quoting `reply_to` if given.
pub async fn post_reply(
    session: &mut Session,
    text: &str,
    reply_to: Option<disvoice_protocol::MessageId>,
) -> disvoice_protocol::ChatMessage {
    let channel_id = session.server.channels[0].id;
    let body = MessageBody::new(text).unwrap();
    let content = OutgoingContent::new(Some(body), UploadIds::new(Vec::new()).unwrap()).unwrap();
    let request = ClientMessage::SendMessage {
        channel_id,
        content,
        reply_to,
    };
    session.ask(request).await.0.unwrap();
    let created = session
        .wait_for(|m| matches!(m, ServerMessage::MessageCreated { .. }))
        .await;
    let ServerMessage::MessageCreated { message } = created else {
        unreachable!()
    };
    message
}

/// `auth` of `client` as `text`, expected to be refused: the error.
pub async fn refused_login(server: SocketAddr, client: &Client, text: &str) -> ErrorCode {
    let mut raw = Raw::open(server).await;
    raw.auth(&client.identity, text, disvoice_protocol::PROTOCOL_VERSION)
        .await;
    let ServerMessage::Error { error, .. } = raw.error().await else {
        unreachable!()
    };
    assert!(matches!(raw.receive().await, Received::Closed));
    error
}

/// `set_status`; the answer and the messages received before it.
pub async fn set_status(
    session: &mut Session,
    status: Status,
) -> (Result<(), ErrorCode>, Vec<ServerMessage>) {
    let request = ClientMessage::Profile(ProfileRequest::SetStatus { status });
    session.ask(request).await
}

/// A message that tells who is connected and how: `user_connected`,
/// `user_disconnected` or `status_changed`.
pub fn is_presence(message: &ServerMessage) -> bool {
    matches!(
        message,
        ServerMessage::UserConnected { .. }
            | ServerMessage::UserDisconnected { .. }
            | ServerMessage::Profile(ProfileEvent::StatusChanged { .. })
    )
}

/// The presence messages among `messages`, in order.
pub fn presences(messages: &[ServerMessage]) -> Vec<ServerMessage> {
    messages
        .iter()
        .filter(|m| is_presence(m))
        .cloned()
        .collect()
}

/// `status_changed` of `user_id` to `status`.
pub fn status_changed(user_id: UserId, status: Status) -> ServerMessage {
    ServerMessage::Profile(ProfileEvent::StatusChanged { user_id, status })
}

/// `user_connected` of `user_id` with `status`?
pub fn is_connected(message: &ServerMessage, user_id: UserId, status: Status) -> bool {
    matches!(
        message,
        ServerMessage::UserConnected { user } if user.user_id == user_id && user.status == status
    )
}

/// `user_disconnected` of `user_id`.
pub fn disconnected(user_id: UserId) -> ServerMessage {
    ServerMessage::UserDisconnected { user_id }
}

/// Tagline of the tests.
pub fn tagline(text: &str) -> Tagline {
    Tagline::new(text).unwrap()
}

/// Link of the tests.
pub fn link(site: LinkSite, handle: &str) -> ProfileLink {
    ProfileLink {
        site,
        handle: LinkHandle::new(handle).unwrap(),
    }
}

/// `set_tagline`.
pub async fn set_tagline(
    session: &mut Session,
    text: Option<&str>,
) -> (Result<(), ErrorCode>, Vec<ServerMessage>) {
    let tagline = text.map(tagline);
    session
        .ask(ClientMessage::Profile(ProfileRequest::SetTagline {
            tagline,
        }))
        .await
}

/// `set_links`.
pub async fn set_links(
    session: &mut Session,
    links: &[ProfileLink],
) -> (Result<(), ErrorCode>, Vec<ServerMessage>) {
    let links = ProfileLinks::new(links.to_vec()).unwrap();
    session
        .ask(ClientMessage::Profile(ProfileRequest::SetLinks { links }))
        .await
}

/// `clear_tagline` of `user_id`.
pub async fn clear_tagline(
    session: &mut Session,
    user_id: UserId,
) -> (Result<(), ErrorCode>, Vec<ServerMessage>) {
    session
        .ask(ClientMessage::Profile(ProfileRequest::ClearTagline {
            user_id,
        }))
        .await
}

/// `remove_link` of `user_id`.
pub async fn remove_link(
    session: &mut Session,
    user_id: UserId,
    link: ProfileLink,
) -> (Result<(), ErrorCode>, Vec<ServerMessage>) {
    session
        .ask(ClientMessage::Profile(ProfileRequest::RemoveLink {
            user_id,
            link,
        }))
        .await
}

/// `profile_changed` of `user_id`.
pub fn profile_changed(user_id: UserId) -> ServerMessage {
    ServerMessage::Profile(ProfileEvent::ProfileChanged { user_id })
}

/// `profile_moderated` with `action`.
pub fn profile_moderated(action: ProfileModeration) -> ServerMessage {
    ServerMessage::Profile(ProfileEvent::ProfileModerated { action })
}

/// A profile message (`profile_changed`, `profile_moderated`)?
pub fn is_profile_news(message: &ServerMessage) -> bool {
    matches!(
        message,
        ServerMessage::Profile(
            ProfileEvent::ProfileChanged { .. } | ProfileEvent::ProfileModerated { .. }
        )
    )
}

/// `join_voice` of the voice channel `name`.
pub fn join_voice(session: &Session, name: &str) -> ClientMessage {
    ClientMessage::JoinVoice {
        channel_id: session.channel(name),
        self_voice: SelfVoice::Open,
    }
}

/// Messages of `session` up to the first one that satisfies `last`,
/// included.
pub async fn until(
    session: &mut Session,
    last: impl Fn(&ServerMessage) -> bool,
) -> Vec<ServerMessage> {
    let mut seen = Vec::new();
    loop {
        let message = session.next().await;
        let done = last(&message);
        seen.push(message);
        if done {
            return seen;
        }
    }
}

/// Same, for each of `observers`.
pub async fn until_each(
    observers: &mut [&mut Session],
    last: impl Fn(&ServerMessage) -> bool,
) -> Vec<Vec<ServerMessage>> {
    let mut seen = Vec::new();
    for observer in observers.iter_mut() {
        seen.push(until(observer, &last).await);
    }
    seen
}

/// `voice_joined` of `user`?
pub fn is_voice_joined(message: &ServerMessage, user: UserId) -> bool {
    matches!(message, ServerMessage::VoiceJoined { user_id, .. } if *user_id == user)
}

/// Reason of the `voice_left` of `user`, if it is one.
pub fn voice_left_of(message: &ServerMessage, user: UserId) -> Option<VoiceLeaveReason> {
    match message {
        ServerMessage::VoiceLeft {
            user_id, reason, ..
        } if *user_id == user => Some(*reason),
        _ => None,
    }
}

/// `role_changed` messages among `messages`.
pub fn role_changes(messages: &[ServerMessage]) -> Vec<ServerMessage> {
    let changes = messages
        .iter()
        .filter(|m| crate::common::roles::changes_roles(m));
    changes.cloned().collect()
}
