//! Requêtes du chat qui touchent aussi l'état local : marquage comme lu
//! (F35) et page d'historique ancrée (F32, F214).

use disvoice_protocol::{ChannelId, ClientMessage, HistoryAnchor, MessageId};

use super::{PendingRequest, RequestError, ServerId, ServerManager};
use crate::state::ServerState;

impl ServerManager {
    /// Marque un canal lu jusqu'à ce message (F35) : tout de suite dans
    /// l'état local, puis auprès du serveur.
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

    /// Demande une page d'historique placée par `anchor` (F32, F214) : la
    /// fenêtre du canal ne prendra plus que cette page-là, une réponse en
    /// retard à une demande précédente n'écrasant rien.
    pub fn fetch_history(
        &mut self,
        id: ServerId,
        channel_id: ChannelId,
        anchor: HistoryAnchor,
    ) -> Result<PendingRequest, RequestError> {
        self.state_mut(id)?.history_requested(channel_id, anchor);
        self.submit(id, ClientMessage::FetchHistory { channel_id, anchor })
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
