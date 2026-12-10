//! Tools shared by the channel, chat and moderation tests.

#![allow(dead_code)]

use std::time::Duration;

use disvoice_client_core::{Connection, ConnectionError};
use disvoice_protocol::{ErrorCode, ServerMessage};

/// Maximum wait time for an event.
pub const EVENT_TIMEOUT: Duration = Duration::from_secs(5);

/// Waits for the next message that satisfies `wanted`, ignoring the others.
pub async fn wait_for<F>(connection: &mut Connection, wanted: F) -> ServerMessage
where
    F: Fn(&ServerMessage) -> bool,
{
    let waiting = async {
        loop {
            let message = connection.next_message().await.expect("server message");
            if wanted(&message) {
                return message;
            }
        }
    };
    tokio::time::timeout(EVENT_TIMEOUT, waiting)
        .await
        .expect("event expected within the delay")
}

/// Error code of a refused request.
pub fn rejection<T: std::fmt::Debug>(result: Result<T, ConnectionError>) -> ErrorCode {
    match result {
        Err(ConnectionError::Rejected(code)) => code,
        other => panic!("refusal expected, got {other:?}"),
    }
}
