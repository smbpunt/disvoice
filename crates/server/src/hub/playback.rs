//! Broadcast of the queue of a voice channel (F543): the registry does not
//! know who is seated where, the playback task tells it.

use disvoice_protocol::{ChannelId, ServerMessage, UserId};

use super::{Command, HubClosed, HubHandle};

/// Message on the queue of a channel, and those who are in it.
pub(super) struct QueueBroadcast {
    pub(super) channel: ChannelId,
    pub(super) present: Vec<UserId>,
    pub(super) message: ServerMessage,
}

impl HubHandle {
    /// Sends a message on the queue of this voice channel to those of
    /// `present` who see the channel, and to the admins.
    pub(crate) async fn broadcast_queue(
        &self,
        channel: ChannelId,
        present: Vec<UserId>,
        message: ServerMessage,
    ) -> Result<(), HubClosed> {
        let broadcast = QueueBroadcast {
            channel,
            present,
            message,
        };
        self.send(Command::Queue(broadcast)).await
    }
}
