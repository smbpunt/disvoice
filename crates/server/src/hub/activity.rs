//! Activity commands of the registry in the conversations (F327, F328,
//! F286 extended): admit a "typing", tell whether a session's readings are
//! published, forget a conversation a session left.

use disvoice_protocol::{ChannelId, Timestamp, UserId};
use tokio::sync::oneshot;

use super::roster::Roster;
use super::{Command, HubClosed, HubHandle};

/// Activity command of the registry.
pub(super) enum ActivityCommand {
    AdmitTyping {
        user: UserId,
        channel: ChannelId,
        at: Timestamp,
        reply: oneshot::Sender<bool>,
    },
    Shown {
        user: UserId,
        reply: oneshot::Sender<bool>,
    },
    Forget {
        user: UserId,
        channel: ChannelId,
    },
}

pub(super) fn handle(roster: &mut Roster, command: ActivityCommand) {
    match command {
        ActivityCommand::AdmitTyping {
            user,
            channel,
            at,
            reply,
        } => {
            // The requester may have given up.
            let _ = reply.send(roster.admit_typing(user, channel, at));
        }
        ActivityCommand::Shown { user, reply } => {
            // The requester may have given up.
            let _ = reply.send(roster.shows_activity(user));
        }
        ActivityCommand::Forget { user, channel } => roster.forget_typing(user, channel),
    }
}

impl HubHandle {
    /// Is a "typing" of `user` in `channel` at `at` to be relayed: `user`
    /// shown to the others and silent there for 3 s (F327)?
    pub(crate) async fn admit_typing(
        &self,
        user: UserId,
        channel: ChannelId,
        at: Timestamp,
    ) -> Result<bool, HubClosed> {
        let (reply, response) = oneshot::channel();
        let command = ActivityCommand::AdmitTyping {
            user,
            channel,
            at,
            reply,
        };
        self.send(Command::Activity(command)).await?;
        response.await.map_err(|_| HubClosed)
    }

    /// Is `user` connected and shown to the others, so that their readings
    /// are published (F328, F286 extended)?
    pub(crate) async fn shows_activity(&self, user: UserId) -> Result<bool, HubClosed> {
        let (reply, response) = oneshot::channel();
        let command = ActivityCommand::Shown { user, reply };
        self.send(Command::Activity(command)).await?;
        response.await.map_err(|_| HubClosed)
    }

    /// `user` left conversation `channel`: the registry keeps nothing of
    /// it for them.
    pub(crate) async fn forget_conversation(
        &self,
        user: UserId,
        channel: ChannelId,
    ) -> Result<(), HubClosed> {
        let command = ActivityCommand::Forget { user, channel };
        self.send(Command::Activity(command)).await
    }
}
