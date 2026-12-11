//! Registry of connected sessions: a single task owns the list of
//! online users, what each is allowed to see and the policy
//! of the channels, and broadcasts events by filtering them per recipient.
//! The sessions talk to it by messages, without shared state.

mod chat;
mod roster;
mod scope;

use disvoice_protocol::{
    ChannelId, ChatMessage, DisconnectReason, FileToken, OnlineUser, Role, ServerMessage, UserId,
};
use tokio::sync::{mpsc, oneshot};

use crate::config::MaxUsers;
use crate::server_info::Layout;
pub(crate) use chat::ChatEvent;
use roster::GuestChange;
use roster::Roster;
pub(crate) use roster::{FileSession, OnlineSession, Outbox, ServerFull};
pub(crate) use scope::{LayoutRevision, LayoutRevisions, Scope};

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
    /// Online users, oneself included.
    pub(crate) users: Vec<OnlineUser>,
}

enum Command {
    Join {
        session: OnlineSession,
        outbox: Outbox,
        max_users: MaxUsers,
        reply: oneshot::Sender<Result<Ticket, ServerFull>>,
    },
    Leave {
        user_id: UserId,
        serial: u64,
    },
    Files(FileCommand),
    SetRole {
        user_id: UserId,
        role: Role,
    },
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
    Layout(Layout, LayoutRevision),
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

/// File tokens of the sessions (F231).
enum FileCommand {
    Open {
        user_id: UserId,
        serial: u64,
        token: FileToken,
    },
    Find {
        token: FileToken,
        reply: oneshot::Sender<Option<FileSession>>,
    },
}

/// The registry stopped.
#[derive(Debug, Clone, Copy, thiserror::Error)]
#[error("session registry stopped")]
pub(crate) struct HubClosed;

/// Access to the registry, cloneable between sessions.
#[derive(Clone)]
pub(crate) struct HubHandle {
    commands: mpsc::Sender<Command>,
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
    ) -> Result<Result<Ticket, ServerFull>, HubClosed> {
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

    /// Gives session `serial` its file token (F231), before `welcome`.
    pub(crate) async fn open_files(
        &self,
        user_id: UserId,
        serial: u64,
        token: FileToken,
    ) -> Result<(), HubClosed> {
        let command = FileCommand::Open {
            user_id,
            serial,
            token,
        };
        self.send(Command::Files(command)).await
    }

    /// Online session that holds this file token, if any.
    pub(crate) async fn file_session(
        &self,
        token: FileToken,
    ) -> Result<Option<FileSession>, HubClosed> {
        let (reply, response) = oneshot::channel();
        let command = FileCommand::Find { token, reply };
        self.send(Command::Files(command)).await?;
        response.await.map_err(|_| HubClosed)
    }

    /// Changes the role of an online user and broadcasts it to everyone.
    pub(crate) async fn set_role(&self, user_id: UserId, role: Role) -> Result<(), HubClosed> {
        self.send(Command::SetRole { user_id, role }).await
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

    /// New layout: each session receives `layout_changed` with
    /// the channels it sees, and the following broadcasts follow the
    /// new channel policy. Ignored if a more
    /// recent layout has already arrived.
    pub(crate) async fn publish_layout(
        &self,
        layout: Layout,
        revision: LayoutRevision,
    ) -> Result<(), HubClosed> {
        self.send(Command::Layout(layout, revision)).await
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

    /// Warns all sessions of the server shutdown and closes them.
    pub(crate) async fn shutdown(&self) -> Result<(), HubClosed> {
        self.send(Command::Shutdown).await
    }

    async fn send(&self, command: Command) -> Result<(), HubClosed> {
        self.commands.send(command).await.map_err(|_| HubClosed)
    }
}

/// Starts the registry task with the current channel layout.
pub(crate) fn spawn(layout: &Layout) -> HubHandle {
    let (commands, receiver) = mpsc::channel(COMMAND_CAPACITY);
    tokio::spawn(run(receiver, Roster::new(layout)));
    HubHandle { commands }
}

async fn run(mut commands: mpsc::Receiver<Command>, mut roster: Roster) {
    while let Some(command) = commands.recv().await {
        handle(&mut roster, command);
    }
}

fn handle(roster: &mut Roster, command: Command) {
    match command {
        Command::Join {
            session,
            outbox,
            max_users,
            reply,
        } => handle_join(roster, session, outbox, max_users, reply),
        Command::Leave { user_id, serial } => {
            if roster.leave(user_id, serial) {
                let message = ServerMessage::UserDisconnected { user_id };
                roster.broadcast(Some(user_id), &message);
            }
        }
        Command::Files(command) => handle_files(roster, command),
        Command::SetRole { user_id, role } => {
            if roster.set_role(user_id, role) {
                roster.broadcast(None, &ServerMessage::RoleChanged { user_id, role });
            }
        }
        Command::SetGuest { user_id, change } => roster.set_guest(user_id, change),
        Command::SessionOf { user_id, reply } => {
            // The requester may have given up.
            let _ = reply.send(roster.session_of(user_id));
        }
        Command::Broadcast { scope, message } => roster.broadcast_to(scope, &message),
        Command::BroadcastChat { event, message } => roster.broadcast_chat(event, &message),
        Command::Layout(layout, revision) => roster.publish_layout(&layout, revision),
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

fn handle_files(roster: &mut Roster, command: FileCommand) {
    match command {
        FileCommand::Open {
            user_id,
            serial,
            token,
        } => {
            // A session already gone has nothing to open.
            let _ = roster.open_files(user_id, serial, token);
        }
        FileCommand::Find { token, reply } => {
            // The requester may have given up.
            let _ = reply.send(roster.file_session(&token));
        }
    }
}

fn handle_join(
    roster: &mut Roster,
    session: OnlineSession,
    outbox: Outbox,
    max_users: MaxUsers,
    reply: oneshot::Sender<Result<Ticket, ServerFull>>,
) {
    let user = session.user.clone();
    let user_id = user.user_id;
    let joined = match roster.join(session, outbox, max_users) {
        Ok(joined) => joined,
        Err(full) => {
            // The requester may have given up: nothing to cancel.
            let _ = reply.send(Err(full));
            return;
        }
    };
    if let Some(previous) = joined.replaced {
        let reason = DisconnectReason::SessionReplaced;
        // The old session may already be closed.
        let _ = previous.try_send(ServerMessage::Disconnected { reason });
    }
    roster.broadcast(Some(user_id), &ServerMessage::UserConnected { user });
    let ticket = Ticket {
        serial: joined.serial,
        users: roster.users(),
    };
    if reply.send(Ok(ticket)).is_err() && roster.leave(user_id, joined.serial) {
        // The requester disappeared: they will never unregister themselves.
        roster.broadcast(Some(user_id), &ServerMessage::UserDisconnected { user_id });
    }
}

#[cfg(test)]
mod tests;
