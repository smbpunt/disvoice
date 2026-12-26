//! Tools for the tests of the rights and settings of the music and videos,
//! set by the requests and by the file (F541, F542, F545, F546).

#![allow(dead_code)]

use std::net::SocketAddr;

use disvoice_protocol::{
    ChannelId, ChannelInfo, ChannelKind, ClientMessage, CompanionState, DirectEvent, ErrorCode,
    FeatureState, PlaybackEvent, PlaybackPolicy, PlaybackRequest, ServerMessage, ServerSnapshot,
};

use crate::common::Client;
use crate::files_common::Session;

pub const ON: FeatureState = FeatureState::Enabled;
pub const OFF: FeatureState = FeatureState::Disabled;

/// Public keys of the first two test vectors of RFC 8032.
pub const KEY: &str = "d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a";
pub const OTHER_KEY: &str = "3d4017c3e843895a92b70aa74d1b7ebc9c982ccf2ec4968cc0cd55f12af4660c";

/// Asks for a request of music or video.
pub async fn ask(session: &mut Session, request: PlaybackRequest) -> Result<(), ErrorCode> {
    session.ask(ClientMessage::Playback(request)).await.0
}

/// `set_playback_enabled`.
pub async fn switch(session: &mut Session, state: FeatureState) -> Result<(), ErrorCode> {
    ask(session, PlaybackRequest::SetPlaybackEnabled { state }).await
}

/// `set_channel_playback`.
pub async fn set_right(
    session: &mut Session,
    channel_id: ChannelId,
    policy: PlaybackPolicy,
) -> Result<(), ErrorCode> {
    let request = PlaybackRequest::SetChannelPlayback { channel_id, policy };
    ask(session, request).await
}

/// Switch and music program this `playback_status` tells.
pub fn status_of(message: &ServerMessage) -> Option<(FeatureState, CompanionState)> {
    match message {
        ServerMessage::Playback(PlaybackEvent::PlaybackStatus { state, companion }) => {
            Some((*state, companion.clone()))
        }
        _ => None,
    }
}

/// Next `playback_status` told to `session`.
pub async fn next_status(session: &mut Session) -> (FeatureState, CompanionState) {
    let message = session.wait_for(|m| status_of(m).is_some()).await;
    status_of(&message).unwrap()
}

/// `get_playback_status`, and its answer.
pub async fn status(session: &mut Session) -> Result<(FeatureState, CompanionState), ErrorCode> {
    ask(session, PlaybackRequest::GetPlaybackStatus).await?;
    Ok(next_status(session).await)
}

/// State of the music and videos this `server_features_changed` tells.
pub fn switched(message: &ServerMessage) -> Option<FeatureState> {
    match message {
        ServerMessage::Direct(DirectEvent::ServerFeaturesChanged { features }) => {
            assert_eq!(features.music, OFF, "no music program yet");
            Some(features.playback)
        }
        _ => None,
    }
}

/// Next state of the music and videos told to `session`.
pub async fn next_switch(session: &mut Session) -> FeatureState {
    let message = session.wait_for(|m| switched(m).is_some()).await;
    switched(&message).unwrap()
}

/// Right to launch in the channel of this name.
fn right_in(channels: &[ChannelInfo], name: &str) -> PlaybackPolicy {
    let channel = channels
        .iter()
        .find(|channel| channel.name.as_str() == name);
    match channel.unwrap().kind {
        ChannelKind::Voice { playback, .. } => playback,
        ChannelKind::Text => panic!("#{name} is a text channel"),
    }
}

/// Right to launch in the channel of this name, for a newcomer.
pub fn right(state: &ServerSnapshot, name: &str) -> PlaybackPolicy {
    right_in(&state.channels, name)
}

/// Right to launch in the channel of this name, in the next layout told to
/// `session`.
pub async fn next_right(session: &mut Session, name: &str) -> PlaybackPolicy {
    let layout = |message: &ServerMessage| match message {
        ServerMessage::LayoutChanged { channels, .. } => Some(right_in(channels, name)),
        _ => None,
    };
    let message = session.wait_for(|m| layout(m).is_some()).await;
    layout(&message).unwrap()
}

/// State in the `welcome` of a newcomer.
pub async fn welcomed(server: SocketAddr, nickname: &str) -> ServerSnapshot {
    Session::open(server, &Client::new(), nickname).await.server
}

/// All that `session` was told up to now, the broadcasts of the changes
/// already acknowledged included: the registry takes `nickname`, a newcomer,
/// after them.
pub async fn heard(
    session: &mut Session,
    server: SocketAddr,
    nickname: &str,
) -> Vec<ServerMessage> {
    let _newcomer = welcomed(server, nickname).await;
    // Not served yet: the answer comes after what was told before it.
    let request = ClientMessage::Playback(PlaybackRequest::FetchPlayback {
        channel_id: ChannelId::new(1).unwrap(),
    });
    let (_, before) = session.ask(request).await;
    before
}
