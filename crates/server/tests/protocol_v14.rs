//! Protocol 14 (T204), against a real server: a version 13 client is
//! refused, and so are frames out of bounds; out of voice, nothing is
//! launched.

mod common;
mod files_common;
mod raw_common;
mod support;

use common::{Client, config, config_with_admin, start_server};
use disvoice_protocol::{
    ChannelId, ChannelKind, ClientMessage, ErrorCode, FeatureState, MAX_PLAYBACK_MS, MessageId,
    PROTOCOL_VERSION, PlaybackEntryId, PlaybackMedia, PlaybackPolicy, PlaybackReport,
    PlaybackRequest, PlaybackTarget, RequestId, ServerMessage, VideoId,
};
use files_common::Session;
use raw_common::{Raw, Received};
use tokio_tungstenite::tungstenite::Message;

const CHANNELS: &str = "[[channels]]\nname = \"général\"\ntype = \"text\"\n\
     [[channels]]\nname = \"salon\"\ntype = \"voice\"";

/// A client speaking version 13 (0.13.0) receives `unsupported_version` with
/// version 14, then the connection closes.
#[tokio::test]
async fn version_thirteen_clients_are_refused() {
    assert_eq!(PROTOCOL_VERSION, 14);
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config(""), data.path()).await;
    let mut raw = Raw::open(server.local_addr()).await;
    raw.auth(&Client::new().identity, "ancien", 13).await;
    let ServerMessage::Error { request_id, error } = raw.error().await else {
        unreachable!()
    };
    assert_eq!(request_id, Some(RequestId(1)));
    assert_eq!(error, ErrorCode::UnsupportedVersion { server_version: 14 });
    assert!(matches!(raw.receive().await, Received::Closed));
    server.shutdown().await;
}

/// Out of the bounds of their types, the requests of version 14 are
/// `malformed_message`, even for an admin.
#[tokio::test]
async fn frames_out_of_bounds_are_malformed() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, CHANNELS), data.path()).await;
    let mut root = Session::open(server.local_addr(), &admin, "root").await;
    let start = |target: &str| {
        format!(r#""type":"start_playback","text_channel_id":1,"media":"video","target":{target}"#)
    };
    let control =
        |action: &str| format!(r#""type":"control_playback","entry_id":1,"action":{action}"#);
    for body in [
        start(r#"{"kind":"video","video_id":"https://youtu.be/dQw4w9WgXcQ"}"#),
        start(r#"{"kind":"video","video_id":"dQw4w9WgXc"}"#),
        start(&format!(
            r#"{{"kind":"playlist","playlist_id":"{}"}}"#,
            "a".repeat(65)
        )),
        control(&format!(
            r#"{{"kind":"seek","position_ms":{}}}"#,
            MAX_PLAYBACK_MS + 1
        )),
        control(r#"{"kind":"pause"}"#),
        control(r#"{"kind":"set_speed","speed":"8"}"#),
        r#""type":"set_playback_volume","channel_id":2,"volume":101"#.to_owned(),
        r#""type":"search_playback","text":"""#.to_owned(),
        // A message of the music program.
        r#""type":"opened","stream":1,"duration_ms":1000"#.to_owned(),
    ] {
        let frame = format!(r#"{{"request_id":900,{body}}}"#);
        root.raw.send_raw(Message::text(frame)).await;
        let ServerMessage::Error { error, .. } = root.raw.error().await else {
            unreachable!()
        };
        assert_eq!(error, ErrorCode::MalformedMessage, "{body:.90}");
    }
    server.shutdown().await;
}

/// Launches a video or the one of a message; the other requests of version 14
/// have their own tests (`playback_*.rs`).
fn launches(text: ChannelId) -> Vec<ClientMessage> {
    let start = |target| PlaybackRequest::StartPlayback {
        text_channel_id: text,
        media: PlaybackMedia::Video,
        target,
    };
    vec![
        start(PlaybackTarget::Video {
            video_id: VideoId::new("dQw4w9WgXcQ").unwrap(),
        }),
        start(PlaybackTarget::Message {
            message_id: MessageId::new(1).unwrap(),
        }),
    ]
    .into_iter()
    .map(ClientMessage::Playback)
    .collect()
}

/// Out of voice: the same answer for a member and for an admin, nothing is
/// announced; what an entry already over is told changes nothing. `welcome`
/// says that the function is on (T205), without music.
#[tokio::test]
async fn out_of_voice_nothing_is_launched() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, CHANNELS), data.path()).await;
    let address = server.local_addr();
    let root = Session::open(address, &admin, "root").await;
    let alice = Session::open(address, &Client::new(), "alice").await;
    let entry_id = PlaybackEntryId::new(1).unwrap();
    let report =
        |report| ClientMessage::Playback(PlaybackRequest::ReportPlayback { entry_id, report });
    let late = [PlaybackReport::Blocked, PlaybackReport::Live].map(report);
    for mut session in [root, alice] {
        let features = session.server.features;
        assert_eq!(features.playback, FeatureState::Enabled);
        assert_eq!(features.music, FeatureState::Disabled);
        assert_eq!(session.server.playbacks, []);
        let text = session.channel("général");
        let refused = launches(text).into_iter();
        let refused = refused.map(|request| (request, Err(ErrorCode::InvalidState)));
        let accepted = late.clone().map(|request| (request, Ok(())));
        for (request, expected) in refused.chain(accepted) {
            let (answer, before) = session.ask(request.clone()).await;
            assert_eq!(answer, expected, "{request:?}");
            let told = |message: &ServerMessage| matches!(message, ServerMessage::Playback(_));
            assert!(!before.iter().any(told), "{before:?}");
        }
    }
    let after = Session::open(address, &Client::new(), "bob").await;
    let voice = after.channel("salon");
    let channel = after.server.channels.iter().find(|c| c.id == voice);
    let ChannelKind::Voice { playback, .. } = channel.unwrap().kind else {
        panic!("a voice channel is expected")
    };
    assert_eq!(playback, PlaybackPolicy::Everyone);
    server.shutdown().await;
}
