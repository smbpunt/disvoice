//! Protocol 11 (T153), against a real server: a version 10 client is
//! refused; an attenuation outside its eleven values too. The priority
//! itself: `voice_priority.rs`; its attenuation: `priority_attenuation.rs`.

mod common;
mod files_common;
mod raw_common;
mod support;

use common::{Client, config, config_with_admin, start_server};
use disvoice_protocol::{
    ClientMessage, ErrorCode, PROTOCOL_VERSION, PriorityAttenuation, PriorityRequest, RequestId,
    ServerMessage,
};
use files_common::Session;
use raw_common::{Raw, Received};
use tokio_tungstenite::tungstenite::Message;

/// A client speaking version 10 (0.9.0) receives `unsupported_version` with
/// the version of the server, then the connection closes.
#[tokio::test]
async fn version_ten_clients_are_refused() {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config(""), data.path()).await;
    let mut raw = Raw::open(server.local_addr()).await;
    raw.auth(&Client::new().identity, "ancien", 10).await;
    let ServerMessage::Error { request_id, error } = raw.error().await else {
        unreachable!()
    };
    assert_eq!(request_id, Some(RequestId(1)));
    let server_version = PROTOCOL_VERSION;
    assert_eq!(error, ErrorCode::UnsupportedVersion { server_version });
    assert!(matches!(raw.receive().await, Received::Closed));
    server.shutdown().await;
}

/// F437: an attenuation outside the eleven values is `malformed_message`,
/// even for an admin, and the value does not change; the eleven are served.
#[tokio::test]
async fn an_attenuation_outside_the_steps_is_refused() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, ""), data.path()).await;
    let address = server.local_addr();
    let mut root = Session::open(address, &admin, "root").await;
    for percent in ["75", "110", "-10", "10.5"] {
        let frame = format!(
            r#"{{"request_id":900,"type":"set_priority_attenuation","percent":{percent}}}"#
        );
        root.raw.send_raw(Message::text(frame)).await;
        let ServerMessage::Error { error, .. } = root.raw.error().await else {
            unreachable!()
        };
        assert_eq!(error, ErrorCode::MalformedMessage, "{percent}");
    }
    let bob = Session::open(address, &Client::new(), "bob").await;
    assert_eq!(
        bob.server.priority_attenuation_percent,
        PriorityAttenuation::DEFAULT
    );
    for percent in (0..=100).step_by(10) {
        let request = PriorityRequest::SetPriorityAttenuation {
            percent: PriorityAttenuation::from_percent(percent).unwrap(),
        };
        let (answer, _) = root.ask(ClientMessage::Priority(request)).await;
        assert_eq!(answer, Ok(()), "{percent}");
    }
    server.shutdown().await;
}
