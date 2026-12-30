//! Protocol 15 (T237), against a real server: music or videos are always
//! said, and the volume of everyone is no more. The refusal of an older
//! client is in `protocol_v16.rs`.

mod common;
mod files_common;
mod raw_common;
mod support;

use common::{Client, config_with_admin, start_server};
use disvoice_protocol::{ErrorCode, ServerMessage};
use files_common::Session;
use tokio_tungstenite::tungstenite::Message;

const CHANNELS: &str = "[[channels]]\nname = \"général\"\ntype = \"text\"\n\
     [[channels]]\nname = \"salon\"\ntype = \"voice\"";

/// F519, F526: what version 15 no longer has, or always asks for, is
/// `malformed_message`, even for an admin.
#[tokio::test]
async fn the_requests_of_version_fourteen_are_malformed() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, CHANNELS), data.path()).await;
    let mut root = Session::open(server.local_addr(), &admin, "root").await;
    for body in [
        r#""type":"set_playback_volume","channel_id":2,"volume":40"#,
        r#""type":"clear_playback_queue","channel_id":2"#,
        r#""type":"stop_playback","channel_id":2"#,
        r#""type":"stop_playback","channel_id":2,"media":"both""#,
        // `before` is required, even for the last place.
        r#""type":"move_playback_entry","entry_id":1"#,
    ] {
        let frame = format!(r#"{{"request_id":900,{body}}}"#);
        root.raw.send_raw(Message::text(frame)).await;
        let ServerMessage::Error { error, .. } = root.raw.error().await else {
            unreachable!()
        };
        assert_eq!(error, ErrorCode::MalformedMessage, "{body}");
    }
    server.shutdown().await;
}
