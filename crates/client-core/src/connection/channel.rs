//! Open WebSocket of a connection: numbered client messages, server messages
//! read one by one.

use std::time::Instant;

use disvoice_protocol::{ClientFrame, ClientMessage, MessageReader, RequestId, ServerMessage};
use futures_util::{SinkExt, StreamExt};
use tokio_tungstenite::tungstenite::Message;

use super::{ConnectionError, Ws};

/// Open WebSocket and request numbering.
pub(super) struct Channel {
    pub(super) ws: Ws,
    next_request: u32,
    reader: MessageReader,
    /// Last frame received, whatever it is (pong included).
    pub(super) last_received: Instant,
    /// Record of what is sent.
    #[cfg(test)]
    pub(super) probe: Option<crate::servers::SentProbe>,
}

impl Channel {
    pub(super) fn new(ws: Ws) -> Self {
        Self {
            ws,
            next_request: 1,
            reader: MessageReader::default(),
            last_received: Instant::now(),
            #[cfg(test)]
            probe: None,
        }
    }

    pub(super) async fn ping(&mut self) -> Result<(), ConnectionError> {
        self.ws.send(Message::Ping(Vec::new().into())).await?;
        Ok(())
    }

    pub(super) async fn send(
        &mut self,
        message: ClientMessage,
    ) -> Result<RequestId, ConnectionError> {
        #[cfg(test)]
        if let Some(probe) = &self.probe {
            probe.record(&message);
        }
        let request_id = RequestId(self.next_request);
        self.next_request = self.next_request.wrapping_add(1);
        let frame = ClientFrame {
            request_id,
            message,
        };
        let text = serde_json::to_string(&frame)
            .map_err(|error| ConnectionError::Protocol(error.to_string()))?;
        self.ws.send(Message::text(text)).await?;
        Ok(request_id)
    }

    /// Next message that this version knows (F622).
    pub(super) async fn receive(&mut self) -> Result<ServerMessage, ConnectionError> {
        loop {
            let message = self.ws.next().await.ok_or(ConnectionError::Closed)??;
            self.last_received = Instant::now();
            return match message {
                Message::Text(text) => match self.reader.read_server_message(text.as_str()) {
                    Ok(Some(message)) => Ok(message),
                    Ok(None) => continue,
                    Err(error) => Err(ConnectionError::Protocol(error.to_string())),
                },
                Message::Close(_) => Err(ConnectionError::Closed),
                Message::Binary(_) => {
                    Err(ConnectionError::Protocol("trame binaire inattendue".into()))
                }
                Message::Ping(_) | Message::Pong(_) | Message::Frame(_) => continue,
            };
        }
    }
}
