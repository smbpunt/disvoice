//! Tools for the profile tests (T102): nickname, profile of a member and
//! number of members, on raw sessions.

#![allow(dead_code)]

use std::net::SocketAddr;

use disvoice_protocol::{
    ClientMessage, ErrorCode, MemberCount, MessageBody, Nickname, OutgoingContent, Profile,
    ProfileEvent, ProfileModeration, ProfileRequest, ServerMessage, UploadIds, UserId,
};

use crate::common::Client;
use crate::files_common::Session;
use crate::raw_common::{Raw, Received};

/// One text channel open to everyone.
pub const GENERAL: &str = "[[channels]]\nname = \"général\"\ntype = \"text\"";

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
