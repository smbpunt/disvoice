//! WebSocket frames: JSON serialization of the protocol messages.

use disvoice_protocol::{ClientFrame, MAX_FRAME_BYTES, PROTOCOL_VERSION, RequestId, ServerMessage};
use futures_util::{SinkExt, StreamExt};
use hyper::upgrade::Upgraded;
use hyper_util::rt::TokioIo;
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::protocol::WebSocketConfig;
use tokio_tungstenite::tungstenite::{Bytes, Message, Utf8Bytes};

/// WebSocket of a client, over TLS, upgraded from its first HTTP request.
pub(crate) type Ws = WebSocketStream<TokioIo<Upgraded>>;

/// Frame received from a client.
#[derive(Debug)]
pub(crate) enum Incoming {
    /// Valid frame.
    Frame(ClientFrame),
    /// Unreadable frame (invalid JSON, binary, out-of-bounds value).
    Malformed,
    /// Reply to a `ping`: its payload.
    Pong(Bytes),
    /// Connection closed or in error.
    Closed,
}

/// First frame of a session, where only `auth` is expected.
#[derive(Debug)]
pub(crate) enum FirstReceived {
    /// Valid frame.
    Frame(ClientFrame),
    /// `auth` of another protocol version that does not decode in this one,
    /// answered by `unsupported_version` rather than `malformed_message`.
    OtherVersion(RequestId),
    /// Unreadable frame.
    Malformed,
    /// Connection closed or in error.
    Closed,
}

/// Read buffer of a session, kept as long as it lives (128 KiB by default in
/// tungstenite). It holds nearly every frame whole; a larger one is read in
/// several times.
const READ_BUFFER_BYTES: usize = 8 * 1024;

/// Read buffer and size limits applied to the WebSocket.
pub(crate) fn websocket_config() -> WebSocketConfig {
    WebSocketConfig::default()
        .read_buffer_size(READ_BUFFER_BYTES)
        .max_message_size(Some(MAX_FRAME_BYTES))
        .max_frame_size(Some(MAX_FRAME_BYTES))
}

/// Decodes the text of a client frame.
fn decode(text: &str) -> Incoming {
    match serde_json::from_str(text) {
        Ok(frame) => Incoming::Frame(frame),
        Err(_) => Incoming::Malformed,
    }
}

/// Decodes the text of the first frame.
fn decode_first(text: &str) -> FirstReceived {
    match serde_json::from_str(text) {
        Ok(frame) => FirstReceived::Frame(frame),
        Err(_) => other_version(text).map_or(FirstReceived::Malformed, FirstReceived::OtherVersion),
    }
}

/// `auth` of another protocol version, which may not decode as a frame of
/// this one (a field added or removed since): the number of its request.
fn other_version(text: &str) -> Option<RequestId> {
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
    Pong(Bytes),
    Closed,
}

/// Waits for the next useful text or pong (the pings of the client are
/// answered by tungstenite).
async fn next_received(ws: &mut Ws) -> Received {
    loop {
        return match ws.next().await {
            Some(Ok(Message::Text(text))) => Received::Text(text),
            Some(Ok(Message::Binary(_))) => Received::Binary,
            Some(Ok(Message::Pong(payload))) => Received::Pong(payload),
            Some(Ok(Message::Ping(_) | Message::Frame(_))) => continue,
            Some(Ok(Message::Close(_)) | Err(_)) | None => Received::Closed,
        };
    }
}

/// Waits for the next useful frame.
pub(crate) async fn receive(ws: &mut Ws) -> Incoming {
    match next_received(ws).await {
        Received::Text(text) => decode(text.as_str()),
        Received::Binary => Incoming::Malformed,
        Received::Pong(payload) => Incoming::Pong(payload),
        Received::Closed => Incoming::Closed,
    }
}

/// Waits for the first frame of a session. A pong is ignored: no ping was
/// sent yet.
pub(crate) async fn receive_first(ws: &mut Ws) -> FirstReceived {
    loop {
        return match next_received(ws).await {
            Received::Text(text) => decode_first(text.as_str()),
            Received::Binary => FirstReceived::Malformed,
            Received::Pong(_) => continue,
            Received::Closed => FirstReceived::Closed,
        };
    }
}

/// Sends a message to the client.
pub(crate) async fn send(ws: &mut Ws, message: &ServerMessage) -> Result<(), SendError> {
    let text = serde_json::to_string(message).map_err(|_| SendError)?;
    ws.send(Message::text(text)).await.map_err(|_| SendError)
}

/// Sends a WebSocket ping: the client returns `payload` once it has read what
/// was sent before (RFC 6455, 5.5.3).
pub(crate) async fn ping(ws: &mut Ws, payload: Bytes) -> Result<(), SendError> {
    let ping = Message::Ping(payload);
    ws.send(ping).await.map_err(|_| SendError)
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
        // The buffer is kept by each session, however small its messages.
        assert_eq!(config.read_buffer_size, 8 * 1024);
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
