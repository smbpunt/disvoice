//! Broadcast of the queue of a voice channel (F543): the registry does not
//! know who is seated where, the playback task tells it. And the answer to a
//! launch, that comes long after its request.

use disvoice_protocol::{ChannelId, ServerMessage, UserId};

use super::roster::Roster;
use super::{Command, HubClosed, HubHandle, Scope};
use crate::rights::SessionKey;

/// Messages of the music and the videos that need more than a scope.
pub(super) enum PlaybackCommand {
    Queue(QueueBroadcast),
    Told {
        scope: Scope,
        messages: Vec<ServerMessage>,
    },
    Answer {
        session: SessionKey,
        message: Box<ServerMessage>,
    },
}

/// Messages on a queue of a channel, in order, and those who are in it.
pub(super) struct QueueBroadcast {
    pub(super) channel: ChannelId,
    pub(super) present: Vec<UserId>,
    pub(super) messages: Vec<ServerMessage>,
}

pub(super) fn handle(roster: &mut Roster, command: PlaybackCommand) {
    match command {
        PlaybackCommand::Queue(broadcast) => roster.broadcast_queue(&broadcast),
        PlaybackCommand::Told { scope, messages } => {
            for message in &messages {
                roster.broadcast_to(scope, message);
            }
        }
        PlaybackCommand::Answer { session, message } => roster.answer(session, *message),
    }
}

impl HubHandle {
    /// Sends these messages on a queue of this voice channel, all at once, to
    /// those of `present` who see the channel, and to the admins.
    pub(crate) async fn broadcast_queue(
        &self,
        channel: ChannelId,
        present: Vec<UserId>,
        messages: Vec<ServerMessage>,
    ) -> Result<(), HubClosed> {
        let broadcast = QueueBroadcast {
            channel,
            present,
            messages,
        };
        let command = PlaybackCommand::Queue(broadcast);
        self.send(Command::Playback(command)).await
    }

    /// Tells `user` what plays or waits in this channel, if they see it: these
    /// messages are one state, handed over at once, that no change can cut in
    /// two.
    pub(crate) async fn tell_playback(
        &self,
        user: UserId,
        channel: ChannelId,
        messages: Vec<ServerMessage>,
    ) -> Result<(), HubClosed> {
        let scope = Scope::Present { channel, user };
        let command = PlaybackCommand::Told { scope, messages };
        self.send(Command::Playback(command)).await
    }

    /// Sends the late answer to a request of `session`, to it alone: a newer
    /// session of the same person numbers its requests anew.
    pub(crate) async fn answer(
        &self,
        session: SessionKey,
        message: ServerMessage,
    ) -> Result<(), HubClosed> {
        let message = Box::new(message);
        let command = PlaybackCommand::Answer { session, message };
        self.send(Command::Playback(command)).await
    }
}
