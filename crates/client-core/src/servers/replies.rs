//! Requests answered to their sender alone, by a message that carries the
//! `request_id` of the request (protocol 6: `storage`, `cleanup_plan`,
//! `cleanup_applied`, `gifs`): the connection hands the answer to the
//! caller that asked, never to the event stream.

use std::future::Future;
use std::pin::Pin;
use std::task::{Context, Poll};

use disvoice_protocol::{ClientMessage, ServerMessage};
use tokio::sync::oneshot;

use super::events::{RequestError, ServerId};
use super::link::LinkCommand;
use super::{ServerManager, is_reserved};

/// Expected answer of a request sent through [`ServerManager::ask`]: the
/// message that answers it, or the server's refusal.
#[derive(Debug)]
pub(crate) struct PendingReply(pub(super) oneshot::Receiver<Result<ServerMessage, RequestError>>);

impl Future for PendingReply {
    type Output = Result<ServerMessage, RequestError>;

    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        Pin::new(&mut self.0)
            .poll(cx)
            .map(|answer| answer.unwrap_or(Err(RequestError::Interrupted)))
    }
}

impl ServerManager {
    /// Sends a request answered by a message of its own (`fetch_storage`,
    /// `plan_cleanup`, `apply_cleanup`, `fetch_gifs`); the returned future
    /// gives that message, or the refusal, without holding the manager.
    pub(crate) fn ask(
        &self,
        id: ServerId,
        message: ClientMessage,
    ) -> Result<PendingReply, RequestError> {
        if is_reserved(&message) {
            return Err(RequestError::Reserved);
        }
        let entry = self.servers.get(&id).ok_or(RequestError::UnknownServer)?;
        let (reply, answer) = oneshot::channel();
        if !entry.link.send(LinkCommand::Ask { message, reply }) {
            return Err(RequestError::NotConnected);
        }
        Ok(PendingReply(answer))
    }

    /// An answer handed back to the application: the conversations it
    /// carries (`conversation`, `conversations`) enter the server's state
    /// first, as an event would (F322, F323). The other answers leave the
    /// state as it is.
    #[cfg(feature = "share")]
    pub(crate) fn reply_received(&mut self, id: ServerId, message: &ServerMessage) {
        if let Some(state) = self
            .servers
            .get_mut(&id)
            .and_then(|entry| entry.state.as_mut())
        {
            state.apply(message);
        }
    }
}
