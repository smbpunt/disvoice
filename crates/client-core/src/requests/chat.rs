//! Requêtes du chat (F30–F35).

use disvoice_protocol::{
    ChannelId, ChatMessage, ClientMessage, HistoryAnchor, HistoryState, MessageBody, MessageId,
    ServerMessage,
};

use crate::connection::{Connection, ConnectionError};

/// Page d'historique reçue en réponse à `fetch_history` (F32, F214).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryPage {
    /// Au plus 50 messages, du plus récent au plus ancien.
    pub messages: Vec<ChatMessage>,
    /// Reste-t-il des messages plus anciens ?
    pub older: HistoryState,
    /// Reste-t-il des messages plus récents ?
    pub newer: HistoryState,
}

impl HistoryPage {
    /// Identifiant à passer en `before` pour la page suivante, s'il en reste une.
    pub fn next_before(&self) -> Option<MessageId> {
        match self.older {
            HistoryState::More => self.messages.last().map(|message| message.id),
            HistoryState::Complete => None,
        }
    }
}

impl Connection {
    /// Envoie un message (F30). Il revient à tous, auteur compris, par
    /// `message_created`.
    pub async fn send_message(
        &mut self,
        channel_id: ChannelId,
        body: MessageBody,
    ) -> Result<(), ConnectionError> {
        self.request(ClientMessage::SendMessage {
            channel_id,
            body,
            reply_to: None,
        })
        .await
    }

    /// Modifie un de ses messages (F33).
    pub async fn edit_message(
        &mut self,
        message_id: MessageId,
        body: MessageBody,
    ) -> Result<(), ConnectionError> {
        self.request(ClientMessage::EditMessage { message_id, body })
            .await
    }

    /// Supprime un message : le sien, ou n'importe lequel pour un admin (F33, F34).
    pub async fn delete_message(&mut self, message_id: MessageId) -> Result<(), ConnectionError> {
        self.request(ClientMessage::DeleteMessage { message_id })
            .await
    }

    /// Charge une page de 50 messages antérieurs à `before` (les plus récents
    /// si `None`), en remontant (F32).
    pub async fn fetch_history(
        &mut self,
        channel_id: ChannelId,
        before: Option<MessageId>,
    ) -> Result<HistoryPage, ConnectionError> {
        self.fetch_history_at(channel_id, HistoryAnchor::older_than(before))
            .await
    }

    /// Charge une page de messages placée par son ancre (F32, F214).
    pub async fn fetch_history_at(
        &mut self,
        channel_id: ChannelId,
        anchor: HistoryAnchor,
    ) -> Result<HistoryPage, ConnectionError> {
        self.request(ClientMessage::FetchHistory { channel_id, anchor })
            .await?;
        // Filtre : un autre message est rendu intact pour `next_message`.
        self.take_message(|message| match message {
            ServerMessage::History {
                channel_id: id,
                messages,
                older,
                newer,
                ..
            } if id == channel_id => Ok(HistoryPage {
                messages,
                older,
                newer,
            }),
            unrelated => Err(Box::new(unrelated)),
        })
        .await
    }

    /// Marque le canal lu jusqu'à ce message (F35).
    pub async fn mark_read(
        &mut self,
        channel_id: ChannelId,
        message_id: MessageId,
    ) -> Result<(), ConnectionError> {
        self.request(ClientMessage::MarkRead {
            channel_id,
            message_id,
        })
        .await
    }
}
