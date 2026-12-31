//! Protocol 16 (T257), against a real server: a page of members is asked with
//! all its fields, bounded. The refusal of an older client is in
//! `protocol_v17.rs`.

mod common;
mod files_common;
mod raw_common;
mod support;

use common::{Client, config_with_admin, start_server};
use disvoice_protocol::{ErrorCode, ServerMessage};
use files_common::Session;
use tokio_tungstenite::tungstenite::Message;

/// F584: a page without all its fields, or with one out of bounds, is
/// `malformed_message`, even for an admin.
#[tokio::test]
async fn incomplete_pages_are_malformed() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, ""), data.path()).await;
    let mut root = Session::open(server.local_addr(), &admin, "root").await;
    let long = "x".repeat(33);
    for body in [
        r#""type":"fetch_offline_members""#.to_owned(),
        r#""type":"fetch_offline_members","query":null,"filter":"everyone""#.to_owned(),
        r#""type":"fetch_bans","after":null"#.to_owned(),
        r#""type":"fetch_bans","query":"","after":null"#.to_owned(),
        format!(
            r#""type":"fetch_offline_members","query":"{long}","filter":"everyone","after":null"#
        ),
        // The date of a cursor is always said, even without one.
        r#""type":"fetch_offline_members","query":null,"filter":"everyone","after":{"user_id":2}"#
            .to_owned(),
        r#""type":"fetch_bans","query":null,"after":{"banned_at":1,"public_key":"00"}"#.to_owned(),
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
