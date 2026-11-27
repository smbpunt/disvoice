//! Trames WebSocket : sérialisation JSON des messages du protocole.

use disvoice_protocol::{ClientFrame, MAX_FRAME_BYTES, ServerMessage};
use futures_util::{SinkExt, StreamExt};
use tokio::net::TcpStream;
use tokio_rustls::server::TlsStream;
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::protocol::WebSocketConfig;

/// WebSocket d'un client, sur TLS.
pub(crate) type Ws = WebSocketStream<TlsStream<TcpStream>>;

/// Trame reçue d'un client.
#[derive(Debug)]
pub(crate) enum Incoming {
    /// Trame valide.
    Frame(ClientFrame),
    /// Trame illisible (JSON invalide, binaire, valeur hors bornes).
    Malformed,
    /// Connexion fermée ou en erreur.
    Closed,
}

/// Limites de taille appliquées au WebSocket.
pub(crate) fn websocket_config() -> WebSocketConfig {
    WebSocketConfig::default()
        .max_message_size(Some(MAX_FRAME_BYTES))
        .max_frame_size(Some(MAX_FRAME_BYTES))
}

/// Décode le texte d'une trame client.
pub(crate) fn decode(text: &str) -> Incoming {
    match serde_json::from_str(text) {
        Ok(frame) => Incoming::Frame(frame),
        Err(_) => Incoming::Malformed,
    }
}

/// Attend la prochaine trame utile (les ping/pong sont gérés par tungstenite).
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

/// Envoie un message au client.
pub(crate) async fn send(ws: &mut Ws, message: &ServerMessage) -> Result<(), SendError> {
    let text = serde_json::to_string(message).map_err(|_| SendError)?;
    ws.send(Message::text(text)).await.map_err(|_| SendError)
}

/// Échec d'envoi : la connexion est perdue.
#[derive(Debug, Clone, Copy, thiserror::Error)]
#[error("envoi impossible, connexion perdue")]
pub(crate) struct SendError;

#[cfg(test)]
mod tests {
    use super::*;

    /// Au-delà de 64 Kio, tungstenite refuse le message et la session se
    /// ferme (`Incoming::Closed`).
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
