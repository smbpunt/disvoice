//! How the registry gets the rights: from the database thread, in its queue
//! of commands, before any command that follows the change. A full state,
//! gathered elsewhere, leaves only if no table came since it was begun.

use std::sync::Arc;

use disvoice_protocol::{ServerMessage, UserId};
use tokio::sync::{mpsc, oneshot};

use super::roster::Roster;
use super::{Command, HubClosed, HubHandle};
use crate::rights::{Denied, Met, RightsRevision, RightsTable};
use crate::storage::RightsFollower;

/// What the registry is asked about the rights.
pub(super) enum RightsCommand {
    Follow(Arc<RightsTable>),
    Repeat(Repeated),
    Revision {
        reply: oneshot::Sender<RightsRevision>,
    },
    Kick {
        by: UserId,
        user: (UserId, Met),
        reply: oneshot::Sender<Result<bool, Denied>>,
    },
    SendState {
        user_id: UserId,
        since: RightsRevision,
        message: Option<Box<ServerMessage>>,
        reply: oneshot::Sender<StateSent>,
    },
}

/// What is told again although it did not change: whoever asked for a change
/// without effect, and the others, hear its result all the same.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Repeated {
    /// The channels, `layout_changed`.
    Layout,
    /// The roles of this user, `member_roles_changed`.
    Role(UserId),
}

/// Did a full state leave?
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StateSent {
    /// It shows the rights that the registry applies.
    Current,
    /// The rights changed since it was begun: it would undo what was told
    /// after it. Not sent, to be gathered again.
    Outdated,
}

pub(super) fn handle(roster: &mut Roster, command: RightsCommand) {
    match command {
        RightsCommand::Follow(table) => roster.follow(table),
        RightsCommand::Repeat(repeated) => roster.repeat(repeated),
        RightsCommand::Revision { reply } => {
            // The requester may have given up.
            let _ = reply.send(roster.rights_revision());
        }
        RightsCommand::Kick { by, user, reply } => {
            // The requester may have given up: the kick takes place anyway.
            let _ = reply.send(roster.kick(by, user));
        }
        RightsCommand::SendState {
            user_id,
            since,
            message,
            reply,
        } => {
            let sent = if roster.rights_revision() == since {
                if let Some(message) = message {
                    roster.send_state(user_id, *message);
                }
                StateSent::Current
            } else {
                StateSent::Outdated
            };
            // The requester may have given up.
            let _ = reply.send(sent);
        }
    }
}

impl HubHandle {
    /// Number of the rights applied now. Read before a full state is
    /// gathered: what the database says after is at least as recent.
    pub(crate) async fn rights_revision(&self) -> Result<RightsRevision, HubClosed> {
        let (reply, response) = oneshot::channel();
        let command = RightsCommand::Revision { reply };
        self.send(Command::Rights(command)).await?;
        response.await.map_err(|_| HubClosed)
    }

    /// Tells again, as it is now, what a change without effect asked for.
    pub(crate) async fn repeat(&self, repeated: Repeated) -> Result<(), HubClosed> {
        let command = RightsCommand::Repeat(repeated);
        self.send(Command::Rights(command)).await
    }

    /// Disconnects a user, met so, for `by`, if they may at that very moment; `false`
    /// if the user was offline.
    pub(crate) async fn kick(
        &self,
        by: UserId,
        user: (UserId, Met),
    ) -> Result<Result<bool, Denied>, HubClosed> {
        let (reply, response) = oneshot::channel();
        let command = RightsCommand::Kick { by, user, reply };
        self.send(Command::Rights(command)).await?;
        response.await.map_err(|_| HubClosed)
    }

    /// Sends this full state to this user alone, unless the rights changed
    /// `since` it was begun; without a state, only tells whether they did.
    pub(crate) async fn send_state(
        &self,
        user_id: UserId,
        since: RightsRevision,
        message: Option<ServerMessage>,
    ) -> Result<StateSent, HubClosed> {
        let (reply, response) = oneshot::channel();
        let command = RightsCommand::SendState {
            user_id,
            since,
            message: message.map(Box::new),
            reply,
        };
        self.send(Command::Rights(command)).await?;
        response.await.map_err(|_| HubClosed)
    }
}

/// Weak access to the registry: the database thread must not keep it alive.
pub(super) struct Follower(mpsc::WeakSender<Command>);

impl Follower {
    pub(super) fn new(commands: &mpsc::Sender<Command>) -> Self {
        Self(commands.downgrade())
    }
}

impl RightsFollower for Follower {
    fn follow(&self, table: Arc<RightsTable>) {
        // Stopped: so is the server.
        if let Some(commands) = self.0.upgrade() {
            let command = Command::Rights(RightsCommand::Follow(table));
            let _ = commands.blocking_send(command);
        }
    }
}

#[cfg(test)]
impl HubHandle {
    /// Hands over a table as the database thread does.
    pub(crate) async fn follow(&self, table: Arc<RightsTable>) {
        let command = Command::Rights(RightsCommand::Follow(table));
        let handed = self.send(command).await;
        handed.expect("the registry runs");
    }
}
