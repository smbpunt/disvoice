//! The WebSocket of the music program: its messages, each within a delay.

use std::time::Duration;

use disvoice_protocol::companion::ToCompanion;
use futures_util::{SinkExt, StreamExt};
use tokio_tungstenite::tungstenite::{Bytes, Message, Utf8Bytes};

use crate::clock::Timer;
use crate::net::transport::Ws;

/// Longest silence of a program: it gives a sign of life every 10 s.
const SILENCE: Duration = Duration::from_secs(30);

/// Longest wait for a message to leave.
const SEND_LIMIT: Duration = Duration::from_secs(10);

/// What the program sends.
#[derive(Debug)]
pub(super) enum Heard {
    /// A text, not decoded yet.
    Text(Utf8Bytes),
    /// Frames of music, not decoded yet.
    Binary(Bytes),
    /// A sign of life, already answered.
    Sign,
}

/// The connection is over: closed, in error, too long a message, or silent.
#[derive(Debug, Clone, Copy, thiserror::Error)]
#[error("connection of the music program lost")]
pub(super) struct Lost;

/// Connection of a program.
pub(super) struct Link<'a> {
    ws: &'a mut Ws,
    timer: &'a dyn Timer,
    /// When it last said anything.
    heard: Duration,
}

impl<'a> Link<'a> {
    pub(super) fn new(ws: &'a mut Ws, timer: &'a dyn Timer) -> Self {
        let heard = timer.elapsed();
        Self { ws, timer, heard }
    }

    /// Next message. Can be abandoned without losing any.
    pub(super) async fn receive(&mut self) -> Result<Heard, Lost> {
        let message = tokio::select! {
            message = self.ws.next() => message,
            () = self.timer.reach(self.heard + SILENCE) => return Err(Lost),
        };
        self.heard = self.timer.elapsed();
        match message {
            Some(Ok(Message::Text(text))) => Ok(Heard::Text(text)),
            Some(Ok(Message::Binary(frames))) => Ok(Heard::Binary(frames)),
            // The library answers a ping by itself.
            Some(Ok(Message::Ping(_) | Message::Pong(_) | Message::Frame(_))) => Ok(Heard::Sign),
            Some(Ok(Message::Close(_)) | Err(_)) | None => Err(Lost),
        }
    }

    /// Next message that is no sign of life, within `limit`; `None`: it did
    /// not come in time.
    pub(super) async fn receive_within(&mut self, limit: Duration) -> Result<Option<Heard>, Lost> {
        let timer = self.timer;
        let deadline = timer.elapsed() + limit;
        let said = async {
            loop {
                match self.receive().await? {
                    Heard::Sign => {}
                    heard @ (Heard::Text(_) | Heard::Binary(_)) => return Ok(Some(heard)),
                }
            }
        };
        tokio::select! {
            said = said => said,
            () = timer.reach(deadline) => Ok(None),
        }
    }

    /// Sends a message.
    pub(super) async fn send(&mut self, message: &ToCompanion) -> Result<(), Lost> {
        let text = serde_json::to_string(message).map_err(|_| Lost)?;
        let limit = self.timer.elapsed() + SEND_LIMIT;
        tokio::select! {
            sent = self.ws.send(Message::text(text)) => sent.map_err(|_| Lost),
            () = self.timer.reach(limit) => Err(Lost),
        }
    }

    /// Says that the connection is over.
    pub(super) async fn close(self) {
        let limit = self.timer.elapsed() + SEND_LIMIT;
        // Lost or not, there is nothing more to do.
        tokio::select! {
            _ = self.ws.close(None) => {}
            () = self.timer.reach(limit) => {}
        }
    }
}
