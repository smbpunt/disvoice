//! Protocol 11 (T153), against a real server: a version 10 client is
//! refused; `welcome` carries the default attenuation, and the two requests
//! are not served yet (T154, T155).

mod common;
mod files_common;
mod raw_common;
mod support;

use common::{Client, config, config_with_admin, start_server};
use disvoice_protocol::{
    ClientMessage, ErrorCode, PROTOCOL_VERSION, PriorityAttenuation, PriorityRequest,
    PriorityState, RequestId, ServerMessage,
};
use files_common::Session;
use raw_common::{Raw, Received};

/// A client speaking version 10 (0.9.0) receives `unsupported_version` with
/// version 11, then the connection closes.
#[tokio::test]
async fn version_ten_clients_are_refused() {
    assert_eq!(PROTOCOL_VERSION, 11);
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config(""), data.path()).await;
    let mut raw = Raw::open(server.local_addr()).await;
    raw.auth(&Client::new().identity, "ancien", 10).await;
    let ServerMessage::Error { request_id, error } = raw.error().await else {
        unreachable!()
    };
    assert_eq!(request_id, Some(RequestId(1)));
    assert_eq!(error, ErrorCode::UnsupportedVersion { server_version: 11 });
    assert!(matches!(raw.receive().await, Received::Closed));
    server.shutdown().await;
}

/// The attenuation is 70 % in `welcome` (F437); both requests answer
/// `invalid_state` and spread nothing.
#[tokio::test]
async fn priority_requests_are_not_served_yet() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, ""), data.path()).await;
    let mut root = Session::open(server.local_addr(), &admin, "root").await;
    assert_eq!(
        root.server.priority_attenuation_percent,
        PriorityAttenuation::DEFAULT
    );
    let requests = [
        PriorityRequest::SetPrioritySpeaker {
            state: PriorityState::Priority,
        },
        PriorityRequest::SetPriorityAttenuation {
            percent: PriorityAttenuation::from_percent(40).unwrap(),
        },
    ];
    for request in requests {
        let (answer, heard) = root.ask(ClientMessage::Priority(request)).await;
        assert_eq!(answer, Err(ErrorCode::InvalidState));
        assert!(
            !heard
                .iter()
                .any(|message| matches!(message, ServerMessage::Priority(_))),
            "{heard:?}"
        );
    }
    server.shutdown().await;
}
