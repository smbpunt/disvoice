//! Requests answered to their sender alone ([`Command::Ask`]): the engine
//! awaits each answer outside its loop and hands it back to the model with
//! what it was for.
//!
//! [`Command::Ask`]: crate::app::command::Command::Ask

use disvoice_protocol::ServerMessage;
use tokio::sync::mpsc;

use crate::app::command::Asked;
use crate::servers::{PendingReply, RequestError, ServerId};

/// Answer handed back to the model.
pub(super) type Reply = (ServerId, Asked, Result<ServerMessage, RequestError>);

/// Answers awaited, delivered in the order they come.
pub(super) struct Asks {
    sender: mpsc::UnboundedSender<Reply>,
    receiver: mpsc::UnboundedReceiver<Reply>,
}

impl Asks {
    pub(super) fn new() -> Self {
        let (sender, receiver) = mpsc::unbounded_channel();
        Self { sender, receiver }
    }

    /// Awaits the answer of a request sent (or refused before leaving,
    /// rendered the same way as a server refusal).
    pub(super) fn wait(
        &self,
        server: ServerId,
        asked: Asked,
        pending: Result<PendingReply, RequestError>,
    ) {
        match pending {
            Ok(pending) => {
                let sender = self.sender.clone();
                tokio::spawn(async move {
                    // Engine stopped: nobody left to tell.
                    let _ = sender.send((server, asked, pending.await));
                });
            }
            Err(error) => {
                let _ = self.sender.send((server, asked, Err(error)));
            }
        }
    }

    /// Next answer; never `None` while the engine holds `self`.
    pub(super) async fn next(&mut self) -> Option<Reply> {
        self.receiver.recv().await
    }
}
