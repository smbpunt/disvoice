//! Registry of connected sessions: a single task owns the list of
//! online users, what each is allowed to see and the policy
//! of the channels, and broadcasts events by filtering them per recipient.
//! The sessions talk to it by messages, without shared state.

mod activity;
mod chat;
mod conversation;
mod files;
mod join;
mod playback;
mod presence;
mod profile;
mod rights;
mod roster;
mod scope;
mod sightings;

use std::sync::Arc;

use disvoice_protocol::{
    ChannelId, ChatMessage, DisconnectReason, Nickname, OnlineUser, ServerMessage, UserId,
};
use tokio::sync::{mpsc, oneshot};

use crate::clock::Clock;
use crate::config::MaxUsers;
use crate::storage::RightsFollower;
pub(crate) use chat::ChatEvent;
pub(crate) use conversation::{Delivery, Reader};
pub(crate) use rights::{Repeated, StateSent};
use roster::GuestChange;
use roster::Roster;
pub(crate) use roster::{
    AvatarChange, AvatarUpdate, FileSession, OnlineSession, Outbox, ProfileRevision,
    ProfileRevisions, Rename, ServerFull,
};
pub(crate) use scope::{MembersNews, Person, Scope};
use sightings::SightingOutlet;
pub(crate) use sightings::{OfflineMembers, Passage, Sighting, Sightings};

/// Capacity of the send queue of each session.
pub(crate) const OUTBOX_CAPACITY: usize = 256;

/// Capacity of the command queue of the registry.
const COMMAND_CAPACITY: usize = 1024;

/// Session entered in the registry.
#[derive(Debug)]
pub(crate) struct Ticket {
    /// Number of the session, to unregister without touching a more
    /// recent session of the same identity.
    pub(crate) serial: u64,
    /// Online users the session sees, oneself included (F286).
    pub(crate) users: Vec<OnlineUser>,
    /// Nickname of the session, with any rename written since its login
    /// read the database (F279).
    pub(crate) nickname: Nickname,
}

/// Why a session does not enter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub(crate) enum JoinRefused {
    /// Maximum number of connected users reached.
    #[error(transparent)]
    Full(#[from] ServerFull),
    /// The last table does not know this identity: it would have no right.
    #[error("identity without rights")]
    Unknown,
}

enum Command {
    Join {
        session: OnlineSession,
        outbox: Outbox,
        max_users: MaxUsers,
        reply: oneshot::Sender<Result<Ticket, JoinRefused>>,
    },
    Leave {
        user_id: UserId,
        serial: u64,
    },
    Activity(activity::ActivityCommand),
    Files(files::FileCommand),
    Presence(presence::PresenceCommand),
    Profile(profile::ProfileCommand),
    SetGuest {
        user_id: UserId,
        change: GuestChange,
    },
    SessionOf {
        user_id: UserId,
        reply: oneshot::Sender<Option<OnlineSession>>,
    },
    Broadcast {
        scope: Scope,
        message: ServerMessage,
    },
    BroadcastChat {
        event: ChatEvent,
        message: ChatMessage,
    },
    Deliver {
        readers: Vec<Reader>,
        delivery: Delivery,
    },
    Playback(playback::PlaybackCommand),
    Rights(rights::RightsCommand),
    SendTo {
        user_id: UserId,
        message: ServerMessage,
    },
    Sessions {
        reply: oneshot::Sender<Vec<OnlineSession>>,
    },
    Disconnect {
        user_id: UserId,
        reason: DisconnectReason,
        reply: oneshot::Sender<bool>,
    },
    Shutdown,
}

/// The registry stopped.
#[derive(Debug, Clone, Copy, thiserror::Error)]
#[error("session registry stopped")]
pub(crate) struct HubClosed;

/// Access to the registry, cloneable between sessions.
#[derive(Clone)]
pub(crate) struct HubHandle {
    commands: mpsc::Sender<Command>,
    /// Numbers of the nicknames and pictures read or written (F278, F298).
    revisions: ProfileRevisions,
}

impl HubHandle {
    /// Registers an authenticated session if the server has fewer than
    /// `max_users` sessions, a limit read from the database at each connection. An
    /// older session of the same identity is replaced.
    pub(crate) async fn join(
        &self,
        session: OnlineSession,
        outbox: Outbox,
        max_users: MaxUsers,
    ) -> Result<Result<Ticket, JoinRefused>, HubClosed> {
        let (reply, response) = oneshot::channel();
        self.send(Command::Join {
            session,
            outbox,
            max_users,
            reply,
        })
        .await?;
        response.await.map_err(|_| HubClosed)
    }

    /// Unregisters a session.
    pub(crate) async fn leave(&self, user_id: UserId, serial: u64) -> Result<(), HubClosed> {
        self.send(Command::Leave { user_id, serial }).await
    }

    /// Invites `user_id` into this reserved channel (F110): they see its voice
    /// until `leave_guest`.
    pub(crate) async fn enter_guest(
        &self,
        user_id: UserId,
        channel: ChannelId,
    ) -> Result<(), HubClosed> {
        let command = Command::SetGuest {
            user_id,
            change: GuestChange::Enter(channel),
        };
        self.send(command).await
    }

    /// End of the invitation of `user_id` in `channel`, if they are still
    /// invited: they receive the layout without this channel.
    pub(crate) async fn leave_guest(
        &self,
        user_id: UserId,
        channel: ChannelId,
    ) -> Result<(), HubClosed> {
        let command = Command::SetGuest {
            user_id,
            change: GuestChange::Leave(channel),
        };
        self.send(command).await
    }

    /// Online session of this user, with their role and invitation
    /// up to date.
    pub(crate) async fn session_of(
        &self,
        user_id: UserId,
    ) -> Result<Option<OnlineSession>, HubClosed> {
        let (reply, response) = oneshot::channel();
        self.send(Command::SessionOf { user_id, reply }).await?;
        response.await.map_err(|_| HubClosed)
    }

    /// Broadcasts an event to the sessions admitted by `scope`.
    pub(crate) async fn broadcast(
        &self,
        scope: Scope,
        message: ServerMessage,
    ) -> Result<(), HubClosed> {
        self.send(Command::Broadcast { scope, message }).await
    }

    /// Broadcasts a created or edited chat message to those who can
    /// read it, each with the quoted-message variant chosen for them
    /// (F213). `message` is as stored.
    pub(crate) async fn broadcast_chat(
        &self,
        event: ChatEvent,
        message: ChatMessage,
    ) -> Result<(), HubClosed> {
        self.send(Command::BroadcastChat { event, message }).await
    }

    /// Sends an event of a conversation to these readers, those connected
    /// (F316, F325).
    pub(crate) async fn deliver(
        &self,
        readers: Vec<Reader>,
        delivery: Delivery,
    ) -> Result<(), HubClosed> {
        self.send(Command::Deliver { readers, delivery }).await
    }

    /// What hands the registry the new rights, for the database thread. It
    /// does not keep the registry alive.
    pub(crate) fn rights_follower(&self) -> Box<dyn RightsFollower> {
        Box::new(rights::Follower::new(&self.commands))
    }

    /// Sends a message to the session of this user alone.
    pub(crate) async fn send_to(
        &self,
        user_id: UserId,
        message: ServerMessage,
    ) -> Result<(), HubClosed> {
        self.send(Command::SendTo { user_id, message }).await
    }

    /// Online sessions, with what each sees.
    pub(crate) async fn sessions(&self) -> Result<Vec<OnlineSession>, HubClosed> {
        let (reply, response) = oneshot::channel();
        self.send(Command::Sessions { reply }).await?;
        response.await.map_err(|_| HubClosed)
    }

    /// Disconnects a user with this reason; `false` if they were
    /// offline.
    pub(crate) async fn disconnect(
        &self,
        user_id: UserId,
        reason: DisconnectReason,
    ) -> Result<bool, HubClosed> {
        let (reply, response) = oneshot::channel();
        self.send(Command::Disconnect {
            user_id,
            reason,
            reply,
        })
        .await?;
        response.await.map_err(|_| HubClosed)
    }

    /// Warns all sessions of the server shutdown and closes them; nobody
    /// joins any more, and the sightings end with their departures.
    pub(crate) async fn shutdown(&self) -> Result<(), HubClosed> {
        self.send(Command::Shutdown).await
    }

    async fn send(&self, command: Command) -> Result<(), HubClosed> {
        self.commands.send(command).await.map_err(|_| HubClosed)
    }
}

/// Starts the registry task, where nobody has a right before the first table;
/// also returns who it sees come and leave, dated by `clock` (F586).
pub(crate) fn spawn(clock: Arc<dyn Clock>) -> (HubHandle, mpsc::UnboundedReceiver<Sightings>) {
    let (commands, receiver) = mpsc::channel(COMMAND_CAPACITY);
    let (outlet, sightings) = SightingOutlet::new(clock);
    tokio::spawn(run(receiver, Roster::default(), outlet));
    let revisions = ProfileRevisions::default();
    let hub = HubHandle {
        commands,
        revisions,
    };
    (hub, sightings)
}

async fn run(
    mut commands: mpsc::Receiver<Command>,
    mut roster: Roster,
    mut outlet: SightingOutlet,
) {
    while let Some(command) = commands.recv().await {
        // The server is stopping: whoever came in now would leave without a
        // date. Their dropped reply tells it.
        if outlet.is_closed() && matches!(command, Command::Join { .. }) {
            continue;
        }
        let stopping = matches!(command, Command::Shutdown);
        handle(&mut roster, command);
        let (seen, offline) = roster.take_sightings();
        outlet.send(seen, offline);
        if stopping {
            outlet.close();
        }
    }
}

fn handle(roster: &mut Roster, command: Command) {
    match command {
        Command::Join {
            session,
            outbox,
            max_users,
            reply,
        } => join::handle(roster, session, outbox, max_users, reply),
        Command::Leave { user_id, serial } => {
            roster.leave(user_id, serial);
        }
        Command::Activity(command) => activity::handle(roster, command),
        Command::Files(command) => files::handle(roster, command),
        Command::Presence(command) => presence::handle(roster, command),
        Command::Profile(command) => profile::handle(roster, command),
        Command::SetGuest { user_id, change } => roster.set_guest(user_id, change),
        Command::SessionOf { user_id, reply } => {
            // The requester may have given up.
            let _ = reply.send(roster.session_of(user_id));
        }
        Command::Broadcast { scope, message } => roster.broadcast_to(scope, &message),
        Command::BroadcastChat { event, message } => roster.broadcast_chat(event, &message),
        Command::Deliver { readers, delivery } => roster.deliver_to(&readers, &delivery),
        Command::Playback(command) => playback::handle(roster, command),
        Command::Rights(command) => rights::handle(roster, command),
        Command::SendTo { user_id, message } => roster.send_to(user_id, message),
        Command::Sessions { reply } => {
            // The requester may have given up.
            let _ = reply.send(roster.sessions());
        }
        Command::Disconnect {
            user_id,
            reason,
            reply,
        } => {
            // The requester may have given up: the disconnection takes place anyway.
            let _ = reply.send(roster.disconnect(user_id, reason));
        }
        Command::Shutdown => {
            let reason = DisconnectReason::ServerShutdown;
            roster.broadcast(None, &ServerMessage::Disconnected { reason });
            roster.clear();
        }
    }
}

#[cfg(test)]
mod tests;
