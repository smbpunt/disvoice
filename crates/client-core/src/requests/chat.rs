//! Chat requests (F30–F35).

use disvoice_protocol::{
    ChannelId, ChatMessage, ClientMessage, FileIds, History, HistoryAnchor, HistoryState,
    MessageBody, MessageId, OutgoingContent, ServerMessage,
};

use crate::connection::{Connection, ConnectionError};

/// History page received in response to `fetch_history` (F32, F214).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryPage {
    /// At most 50 messages, from newest to oldest.
    pub messages: Vec<ChatMessage>,
    /// Are there older messages left?
    pub older: HistoryState,
    /// Are there newer messages left?
    pub newer: HistoryState,
}

impl HistoryPage {
    /// Identifier to pass as `before` for the next page, if there is one.
    pub fn next_before(&self) -> Option<MessageId> {
        match self.older {
            HistoryState::More => self.messages.last().map(|message| message.id),
            HistoryState::Complete => None,
        }
    }
}

impl Connection {
    /// Sends a message (F30). It comes back to everyone, author included, as
    /// `message_created`.
    pub async fn send_message(
        &mut self,
        channel_id: ChannelId,
        body: MessageBody,
    ) -> Result<(), ConnectionError> {
        self.request(ClientMessage::SendMessage {
            channel_id,
            content: OutgoingContent::text(body),
            reply_to: None,
        })
        .await
    }

    /// Edits one of one's own messages (F33).
    pub async fn edit_message(
        &mut self,
        message_id: MessageId,
        body: MessageBody,
    ) -> Result<(), ConnectionError> {
        self.request(ClientMessage::EditMessage {
            message_id,
            body: Some(body),
            remove_attachments: FileIds::default(),
        })
        .await
    }

    /// Deletes a message: one's own, or any for an admin (F33, F34).
    pub async fn delete_message(&mut self, message_id: MessageId) -> Result<(), ConnectionError> {
        self.request(ClientMessage::DeleteMessage { message_id })
            .await
    }

    /// Loads a page of 50 messages older than `before` (the newest
    /// if `None`), going backwards (F32).
    pub async fn fetch_history(
        &mut self,
        channel_id: ChannelId,
        before: Option<MessageId>,
    ) -> Result<HistoryPage, ConnectionError> {
        self.fetch_history_at(channel_id, HistoryAnchor::older_than(before))
            .await
    }

    /// Loads a page of messages placed by its anchor (F32, F214).
    pub async fn fetch_history_at(
        &mut self,
        channel_id: ChannelId,
        anchor: HistoryAnchor,
    ) -> Result<HistoryPage, ConnectionError> {
        self.request(ClientMessage::FetchHistory { channel_id, anchor })
            .await?;
        // Filter: another message is returned intact for `next_message`.
        self.take_message(|message| match message {
            ServerMessage::History(History {
                channel_id: id,
                messages,
                older,
                newer,
                ..
            }) if id == channel_id => Ok(HistoryPage {
                messages,
                older,
                newer,
            }),
            unrelated => Err(Box::new(unrelated)),
        })
        .await
    }

    /// Marks the channel read up to this message (F35).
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
