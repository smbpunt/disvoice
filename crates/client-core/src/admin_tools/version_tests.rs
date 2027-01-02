//! What the programs say of a server of another version (F622, F623).

use disvoice_protocol::ErrorCode;
use serde_json::Value;

use super::fake::FakeLink;
use super::{LinkError, call_tool};
use crate::servers::{ConnectionStatus, Outdated, StopReason};

/// No connection, because of the versions.
fn stopped(outdated: Outdated) -> LinkError {
    let reason = StopReason::UnsupportedVersion {
        outdated,
        server: 99,
    };
    LinkError::Unavailable(ConnectionStatus::Stopped(reason))
}

/// F622, F623: what comes from the versions says which side to update.
#[tokio::test]
async fn a_refusal_of_the_versions_names_the_side_to_update() {
    let outdated = "demander à son admin de le mettre à jour";
    let cases = [
        (
            LinkError::Rejected(ErrorCode::UnsupportedRequest),
            "ce serveur ne connaît pas cette action",
        ),
        (
            LinkError::Rejected(ErrorCode::Unknown),
            "mettre ce programme à jour",
        ),
        (stopped(Outdated::Server), outdated),
        (stopped(Outdated::Client), "mettre ce programme à jour"),
    ];
    for (refusal, words) in cases {
        let mut link = FakeLink::new();
        link.refusal = Some(refusal.clone());
        let reply = call_tool(&mut link, "read_config", Value::Null).await;
        assert!(reply.is_refused(), "{refusal:?}");
        assert!(
            reply.text().contains(words),
            "{refusal:?}: {}",
            reply.text()
        );
    }
}
