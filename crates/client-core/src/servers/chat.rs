//! Chat requests that also touch the local state: marking as read
//! (F35), anchored history page (F32, F214), and a choice of mine the
//! server acknowledged (F335, F339).

use disvoice_protocol::{ChannelId, ClientMessage, HistoryAnchor, MessageId};

use super::{PendingRequest, RequestError, ServerId, ServerManager};
use crate::state::ServerState;

impl ServerManager {
    /// Marks a channel read up to this message (F35): immediately in
    /// the local state, then with the server.
    pub fn mark_read(
        &mut self,
        id: ServerId,
        channel_id: ChannelId,
        message_id: MessageId,
    ) -> Result<PendingRequest, RequestError> {
        self.state_mut(id)?.mark_read(channel_id, message_id);
        self.submit(
            id,
            ClientMessage::MarkRead {
                channel_id,
                message_id,
            },
        )
    }

    /// Requests a history page placed by `anchor` (F32, F214): the
    /// channel window will take only that page, a late response to a
    /// previous request overwriting nothing.
    pub fn fetch_history(
        &mut self,
        id: ServerId,
        channel_id: ChannelId,
        anchor: HistoryAnchor,
    ) -> Result<PendingRequest, RequestError> {
        self.state_mut(id)?.history_requested(channel_id, anchor);
        self.submit(id, ClientMessage::FetchHistory { channel_id, anchor })
    }

    /// A choice of mine the server acknowledged enters its state (F335,
    /// F339); a server gone or disconnected since has nothing to keep.
    #[cfg(feature = "share")]
    pub(crate) fn chosen(&mut self, id: ServerId, choice: crate::state::DirectChoice) {
        if let Ok(state) = self.state_mut(id) {
            state.chosen(choice);
        }
    }

    fn state_mut(&mut self, id: ServerId) -> Result<&mut ServerState, RequestError> {
        self.servers
            .get_mut(&id)
            .ok_or(RequestError::UnknownServer)?
            .state
            .as_mut()
            .ok_or(RequestError::NotConnected)
    }
}
