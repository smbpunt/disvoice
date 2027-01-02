//! WebSocket frames: JSON serialization of the protocol messages.

use disvoice_protocol::{
    ClientFrame, MAX_FRAME_BYTES, RequestId, ServerMessage, Unreadable, UnreadableFrame,
    is_accepted_version, read_client_frame,
};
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
    /// Unreadable frame (invalid JSON, binary, unknown type, out-of-bounds
    /// value).
    Unreadable(UnreadableFrame),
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
fn decode(text: &str) -> Incoming {
    read_client_frame(text).map_or_else(Incoming::Unreadable, Incoming::Frame)
}

/// A binary frame: no message is one.
const BINARY: Incoming = Incoming::Unreadable(UnreadableFrame {
    request_id: None,
    why: Unreadable::Malformed,
});

/// `auth` of a protocol version that is no longer accepted, which may not
/// decode as a frame of this one: the number of its request.
pub(crate) fn outdated_auth(text: &str) -> Option<RequestId> {
    let value: serde_json::Value = serde_json::from_str(text).ok()?;
    let auth = value.get("type")?.as_str()? == "auth";
    let version = u32::try_from(value.get("protocol_version")?.as_u64()?).ok()?;
    let request_id = u32::try_from(value.get("request_id")?.as_u64()?).ok()?;
    (auth && !is_accepted_version(version)).then_some(RequestId(request_id))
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
        Received::Binary => BINARY,
        Received::Closed => Incoming::Closed,
    }
}

/// Waits for the first frame of a session, the `auth`. `Err`: an `auth` of
/// a version no longer accepted that does not decode in this one, answered by
/// `unsupported_version` rather than `malformed_message`.
pub(crate) async fn receive_auth(ws: &mut Ws) -> Result<Incoming, RequestId> {
    match next_text(ws).await {
        Received::Text(text) => match decode(text.as_str()) {
            Incoming::Unreadable(frame) => {
                outdated_auth(text.as_str()).map_or(Ok(Incoming::Unreadable(frame)), Err)
            }
            incoming => Ok(incoming),
        },
        Received::Binary => Ok(BINARY),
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
    use disvoice_protocol::{OLDEST_PROTOCOL_VERSION, PROTOCOL_VERSION};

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
        for text in ["{", r#"{"request_id":1,"type":"nope"}"#] {
            assert!(matches!(decode(text), Incoming::Unreadable(_)), "{text}");
        }
    }

    /// An `auth` of version 7 (no `status`) gives its request; the same
    /// frame in an accepted or newer version, or another request, gives
    /// nothing (F623).
    #[test]
    fn outdated_versions_are_recognised_in_auth_only() {
        let auth = |version: u32| {
            format!(
                r#"{{"request_id":3,"type":"auth","protocol_version":{version},"nickname":"a"}}"#
            )
        };
        assert_eq!(outdated_auth(&auth(7)), Some(RequestId(3)));
        let under = auth(OLDEST_PROTOCOL_VERSION - 1);
        assert_eq!(outdated_auth(&under), Some(RequestId(3)));
        for version in [
            OLDEST_PROTOCOL_VERSION,
            PROTOCOL_VERSION,
            PROTOCOL_VERSION + 1,
        ] {
            assert_eq!(outdated_auth(&auth(version)), None, "{version}");
        }
        assert_eq!(
            outdated_auth(r#"{"request_id":3,"type":"leave","protocol_version":7}"#),
            None
        );
        assert_eq!(
            outdated_auth(r#"{"type":"auth","protocol_version":7}"#),
            None
        );
        assert_eq!(outdated_auth("{"), None);
    }
}
