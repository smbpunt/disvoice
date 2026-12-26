//! Broadcast of the queue of a voice channel (F543): the registry does not
//! know who is seated where, the playback task tells it. And the answer to a
//! launch, that comes long after its request.

use disvoice_protocol::{ChannelId, ServerMessage, UserId};

use super::roster::Roster;
use super::{Command, HubClosed, HubHandle};
use crate::rights::SessionKey;

/// Messages of the music and the videos that need more than a scope.
pub(super) enum PlaybackCommand {
    Queue(QueueBroadcast),
    Answer {
        session: SessionKey,
        message: ServerMessage,
    },
}

/// Message on the queue of a channel, and those who are in it.
pub(super) struct QueueBroadcast {
    pub(super) channel: ChannelId,
    pub(super) present: Vec<UserId>,
    pub(super) message: ServerMessage,
}

pub(super) fn handle(roster: &mut Roster, command: PlaybackCommand) {
    match command {
        PlaybackCommand::Queue(broadcast) => roster.broadcast_queue(&broadcast),
        PlaybackCommand::Answer { session, message } => roster.answer(session, message),
    }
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
        let command = PlaybackCommand::Queue(broadcast);
        self.send(Command::Playback(command)).await
    }

    /// Sends the late answer to a request of `session`, to it alone: a newer
    /// session of the same person numbers its requests anew.
    pub(crate) async fn answer(
        &self,
        session: SessionKey,
        message: ServerMessage,
    ) -> Result<(), HubClosed> {
        let command = PlaybackCommand::Answer { session, message };
        self.send(Command::Playback(command)).await
    }
}
