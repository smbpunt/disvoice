//! WebSocket frames: JSON serialization of the protocol messages.

use disvoice_protocol::{ClientFrame, MAX_FRAME_BYTES, ServerMessage};
use futures_util::{SinkExt, StreamExt};
use hyper::upgrade::Upgraded;
use hyper_util::rt::TokioIo;
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::protocol::WebSocketConfig;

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

/// Waits for the next useful frame (ping/pong are handled by tungstenite).
pub(crate) async fn receive(ws: &mut Ws) -> Incoming {
    loop {
        return match ws.next().await {
            Some(Ok(Message::Text(text))) => decode(text.as_str()),
            Some(Ok(Message::Binary(_))) => Incoming::Malformed,
            Some(Ok(Message::Ping(_) | Message::Pong(_) | Message::Frame(_))) => continue,
            Some(Ok(Message::Close(_)) | Err(_)) | None => Incoming::Closed,
        };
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
}
