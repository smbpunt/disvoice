//! Tools for the tests of the limits of the videos and of the right to send
//! a webcam, set by the requests and by the file (F469 to F475).

#![allow(dead_code)]

use std::net::SocketAddr;

use disvoice_protocol::{
    ChannelAction, ChannelId, ClientMessage, ErrorCode, FrameRate, SelfVoice, ServerMessage,
    ServerSnapshot, ShareDefinition, ShareStopReason, VideoBitrate, VideoDefinition, VideoEvent,
    VideoLimits, VideoRequest, WebcamBitrate, WebcamDefinition, WebcamsPerChannel,
};

use crate::common::Client;
use crate::common::settings::{Whom, allow, may, set_in};
use crate::files_common::Session;

/// The six keys at the root of the file, in the order of [`lines`].
pub const KEYS: [&str; 6] = [
    "share_max_definition",
    "share_max_frame_rate",
    "share_max_bitrate_kbps",
    "webcams_per_channel",
    "webcam_max_definition",
    "webcam_max_bitrate_kbps",
];

/// The default limits with the `count` first ones of [`KEYS`] changed.
pub fn changed(count: usize) -> VideoLimits {
    let mut limits = VideoLimits::default();
    let steps: [fn(&mut VideoLimits); 6] = [
        |to| to.share_definition = ShareDefinition::new(VideoDefinition::P720).unwrap(),
        |to| to.share_frame_rate = FrameRate::Fps30,
        |to| to.share_bitrate = VideoBitrate::from_kbps(6000).unwrap(),
        |to| to.webcams_per_channel = WebcamsPerChannel::new(4).unwrap(),
        |to| to.webcam_definition = WebcamDefinition::new(VideoDefinition::P480).unwrap(),
        |to| to.webcam_bitrate = WebcamBitrate::new(900).unwrap(),
    ];
    for step in &steps[..count] {
        step(&mut limits);
    }
    limits
}

/// The lines that say `limits` in the file, one per key of [`KEYS`].
pub fn lines(limits: VideoLimits) -> [String; 6] {
    let word = |definition| match definition {
        VideoDefinition::P480 => "480p",
        VideoDefinition::P720 => "720p",
        VideoDefinition::P1080 => "1080p",
        VideoDefinition::P1440 => "1440p",
    };
    let values = [
        format!("\"{}\"", word(limits.share_definition.get())),
        limits.share_frame_rate.fps().to_string(),
        limits.share_bitrate.kbps().to_string(),
        limits.webcams_per_channel.to_string(),
        format!("\"{}\"", word(limits.webcam_definition.get())),
        limits.webcam_bitrate.to_string(),
    ];
    let mut index = 0;
    values.map(|value| {
        index += 1;
        format!("{} = {value}", KEYS[index - 1])
    })
}

/// `set_video_limits` with these limits.
pub async fn set(session: &mut Session, limits: VideoLimits) -> Result<(), ErrorCode> {
    let request = VideoRequest::SetVideoLimits {
        limits: limits.into(),
    };
    session.ask(ClientMessage::Video(request)).await.0
}

/// Who sends a webcam in this channel.
pub async fn set_webcam(
    session: &mut Session,
    channel_id: ChannelId,
    whom: Whom,
) -> Result<(), ErrorCode> {
    let request = set_in(channel_id, allow(ChannelAction::Webcam, whom));
    session.ask(request).await.0
}

/// Limits this message announces.
pub fn announced(message: &ServerMessage) -> Option<VideoLimits> {
    match message {
        ServerMessage::Video(VideoEvent::VideoLimitsChanged { limits }) => Some(*limits),
        _ => None,
    }
}

/// Next limits announced to `session`.
pub async fn next_limits(session: &mut Session) -> VideoLimits {
    let message = session.wait_for(|m| announced(m).is_some()).await;
    announced(&message).unwrap()
}

/// All that `session` has been told up to now. A broadcast goes through the
/// registry, which an answer does not: whoever wants all the broadcasts of
/// the changes already acknowledged calls [`welcomed`] first, whose
/// newcomer the registry takes after them.
pub async fn heard(session: &mut Session) -> Vec<ServerMessage> {
    let views = VideoRequest::SetVideoViews {
        views: Default::default(),
    };
    let (answer, before) = session.ask(ClientMessage::Video(views)).await;
    answer.unwrap();
    before
}

/// State in the `welcome` of a newcomer.
pub async fn welcomed(server: SocketAddr, nickname: &str) -> ServerSnapshot {
    Session::open(server, &Client::new(), nickname).await.server
}

/// Does a newcomer have the right to send a webcam in the channel of this name?
pub fn webcam_right(state: &ServerSnapshot, name: &str) -> bool {
    may(&state.channels, name, ChannelAction::Webcam)
}

/// Sits `session` in `channel_id`.
pub async fn sit(session: &mut Session, channel_id: ChannelId) {
    let join = ClientMessage::JoinVoice {
        channel_id,
        self_voice: SelfVoice::Open,
    };
    session.ask(join).await.0.unwrap();
}

/// `start_webcam`.
pub async fn start_webcam(session: &mut Session) -> Result<(), ErrorCode> {
    let request = ClientMessage::Video(VideoRequest::StartWebcam);
    session.ask(request).await.0
}

/// Waits until the webcam of `session` is turned off, and says why.
pub async fn webcam_lost(session: &mut Session) -> ShareStopReason {
    let own = session.user_id;
    let stopped = |message: &ServerMessage| match message {
        ServerMessage::Video(VideoEvent::WebcamStopped {
            user_id, reason, ..
        }) if *user_id == own => Some(*reason),
        _ => None,
    };
    let message = session.wait_for(|m| stopped(m).is_some()).await;
    stopped(&message).unwrap()
}
