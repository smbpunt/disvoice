//! WebSocket frames: JSON serialization of the protocol messages.

use disvoice_protocol::{ClientFrame, MAX_FRAME_BYTES, PROTOCOL_VERSION, RequestId, ServerMessage};
use futures_util::{SinkExt, StreamExt};
use hyper::upgrade::Upgraded;
use hyper_util::rt::TokioIo;
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::protocol::WebSocketConfig;
use tokio_tungstenite::tungstenite::{Message, Utf8Bytes};

/// WebSocket of a client, over TLS, upgraded from its first HTTP request.
pub(crate) type Ws = WebSocketStream<TokioIo<Upgraded>>;

/// Frame received from a client.
#[derive(Debug)]
pub(crate) enum Incoming {
    /// Valid frame.
    Frame(ClientFrame),
    /// Unreadable frame (invalid JSON, binary, out-of-bounds value).
    Malformed,
    /// Connection closed or in error.
    Closed,
}

/// Size limits applied to the WebSocket.
pub(crate) fn websocket_config() -> WebSocketConfig {
    WebSocketConfig::default()
        .max_message_size(Some(MAX_FRAME_BYTES))
        .max_frame_size(Some(MAX_FRAME_BYTES))
}

/// Decodes the text of a client frame.
pub(crate) fn decode(text: &str) -> Incoming {
    match serde_json::from_str(text) {
        Ok(frame) => Incoming::Frame(frame),
        Err(_) => Incoming::Malformed,
    }
}

/// `auth` of another protocol version, which may not decode as a frame of
/// this one (a field added or removed since): the number of its request.
pub(crate) fn other_version(text: &str) -> Option<RequestId> {
    let value: serde_json::Value = serde_json::from_str(text).ok()?;
    let auth = value.get("type")?.as_str()? == "auth";
    let version = value.get("protocol_version")?.as_u64()?;
    let request_id = u32::try_from(value.get("request_id")?.as_u64()?).ok()?;
    (auth && version != u64::from(PROTOCOL_VERSION)).then_some(RequestId(request_id))
}

/// Next text of the client, not decoded yet: the bytes of the WebSocket
/// message, moved without copy.
enum Received {
    Text(Utf8Bytes),
    Binary,
    Closed,
}

/// Waits for the next useful text (ping/pong are handled by tungstenite).
async fn next_text(ws: &mut Ws) -> Received {
    loop {
        return match ws.next().await {
            Some(Ok(Message::Text(text))) => Received::Text(text),
            Some(Ok(Message::Binary(_))) => Received::Binary,
            Some(Ok(Message::Ping(_) | Message::Pong(_) | Message::Frame(_))) => continue,
            Some(Ok(Message::Close(_)) | Err(_)) | None => Received::Closed,
        };
    }
}

/// Waits for the next useful frame.
pub(crate) async fn receive(ws: &mut Ws) -> Incoming {
    match next_text(ws).await {
        Received::Text(text) => decode(text.as_str()),
        Received::Binary => Incoming::Malformed,
        Received::Closed => Incoming::Closed,
    }
}

/// Waits for the first frame of a session, the `auth`. `Err`: an `auth` of
/// another protocol version that does not decode in this one, answered by
/// `unsupported_version` rather than `malformed_message`.
pub(crate) async fn receive_auth(ws: &mut Ws) -> Result<Incoming, RequestId> {
    match next_text(ws).await {
        Received::Text(text) => match decode(text.as_str()) {
            Incoming::Malformed => {
                other_version(text.as_str()).map_or(Ok(Incoming::Malformed), Err)
            }
            incoming => Ok(incoming),
        },
        Received::Binary => Ok(Incoming::Malformed),
        Received::Closed => Ok(Incoming::Closed),
    }
}

/// Sends a message to the client.
pub(crate) async fn send(ws: &mut Ws, message: &ServerMessage) -> Result<(), SendError> {
    let text = serde_json::to_string(message).map_err(|_| SendError)?;
    ws.send(Message::text(text)).await.map_err(|_| SendError)
}

/// Send failure: the connection is lost.
#[derive(Debug, Clone, Copy, thiserror::Error)]
#[error("send impossible, connection lost")]
pub(crate) struct SendError;

#[cfg(test)]
mod tests {
    use super::*;

    /// Beyond 64 KiB, tungstenite refuses the message and the session
    /// closes (`Incoming::Closed`).
    #[test]
    fn incoming_messages_are_capped_at_64_kib() {
        let config = websocket_config();
        assert_eq!(config.max_message_size, Some(MAX_FRAME_BYTES));
        assert_eq!(config.max_frame_size, Some(MAX_FRAME_BYTES));
        assert_eq!(MAX_FRAME_BYTES, 64 * 1024);
    }

    #[test]
    fn decode_distinguishes_valid_and_malformed() {
        assert!(matches!(
            decode(r#"{"request_id":1,"type":"leave_voice"}"#),
            Incoming::Frame(_)
        ));
        assert!(matches!(decode("{"), Incoming::Malformed));
        assert!(matches!(
            decode(r#"{"request_id":1,"type":"nope"}"#),
            Incoming::Malformed
        ));
    }

    /// An `auth` of version 7 (no `status`) gives its request; the same
    /// frame in version 8, or another request, gives nothing.
    #[test]
    fn other_versions_are_recognised_in_auth_only() {
        let auth = |version: u32| {
            format!(
                r#"{{"request_id":3,"type":"auth","protocol_version":{version},"nickname":"a"}}"#
            )
        };
        assert_eq!(other_version(&auth(7)), Some(RequestId(3)));
        assert_eq!(other_version(&auth(PROTOCOL_VERSION)), None);
        assert_eq!(
            other_version(r#"{"request_id":3,"type":"leave","protocol_version":7}"#),
            None
        );
        assert_eq!(
            other_version(r#"{"type":"auth","protocol_version":7}"#),
            None
        );
        assert_eq!(other_version("{"), None);
    }
}
