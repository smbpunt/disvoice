//! Tools for the tests of the announced videos, shares and webcams, without
//! media.

#![allow(dead_code)]

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use disvoice_protocol::{
    ChannelId, ClientMessage, ServerMessage, ServerSnapshot, ShareAudio, ShareSource,
    ShareStopReason, UserId, VideoEvent, VideoRequest,
};

use crate::common::Client;
use crate::common::settings::Whom;
use crate::voice_common::{Member, VoiceServer, join, set_views, start_with_webcam_right};

pub fn start_share() -> ClientMessage {
    ClientMessage::StartShare {
        source: ShareSource::Screen,
        audio: ShareAudio::Silent,
    }
}

pub fn start_webcam() -> ClientMessage {
    ClientMessage::Video(VideoRequest::StartWebcam)
}

pub fn stop_webcam(user_id: UserId) -> ClientMessage {
    ClientMessage::Video(VideoRequest::StopWebcam { user_id })
}

/// Expected `share_stopped`.
pub fn share_stopped(
    user_id: UserId,
    channel_id: ChannelId,
    reason: ShareStopReason,
) -> ServerMessage {
    ServerMessage::ShareStopped {
        user_id,
        channel_id,
        reason,
    }
}

/// Expected `webcam_stopped`.
pub fn webcam_stopped(
    user_id: UserId,
    channel_id: ChannelId,
    reason: ShareStopReason,
) -> ServerMessage {
    ServerMessage::Video(VideoEvent::WebcamStopped {
        user_id,
        channel_id,
        reason,
    })
}

/// Server whose voice channels give this right to send a webcam, and its
/// admin, connected.
pub async fn server_and_admin(right: Whom) -> (VoiceServer, Member) {
    let client = Client::new();
    let server = start_with_webcam_right(&client, right).await;
    let admin = Member::connect_as(&server, client, "chef").await;
    (server, admin)
}

/// Member connected and seated in `channel`, without WebRTC session.
pub async fn seated(server: &VoiceServer, nickname: &str, channel: ChannelId) -> Member {
    let mut member = Member::connect(server, nickname).await;
    member.request(join(channel)).await.unwrap();
    member
}

/// All that `member` has received up to now, which counts as read.
pub async fn received(member: &mut Member) -> Vec<ServerMessage> {
    // What other sessions caused is on its way at most.
    tokio::time::sleep(Duration::from_millis(300)).await;
    let id = member.connection.send(set_views(&[])).await.unwrap();
    let mut messages = Vec::new();
    loop {
        match member.expect(|_| true).await {
            ServerMessage::Ack { request_id } if request_id == id => return messages,
            message => messages.push(message),
        }
    }
}

/// State that a newcomer receives.
pub async fn state_seen(server: &VoiceServer) -> ServerSnapshot {
    // Nicknames are never given again.
    let since_epoch = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    let nickname = format!("passant{}", since_epoch.as_micros());
    let newcomer = Member::connect(server, &nickname).await;
    let state = newcomer.connection.welcome().server.clone();
    newcomer.connection.close().await.unwrap();
    state
}
