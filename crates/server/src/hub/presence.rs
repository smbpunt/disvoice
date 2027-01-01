//! Presence commands of the registry (F284 to F287): the status of each
//! session, its voice seat, what a session sees of the others, and what is
//! told to those seated in a voice channel only (F171, F440). The
//! registry is the only one to know both; who sees what is decided by its
//! visibility function.

use disvoice_protocol::{ChannelId, OnlineUser, ServerMessage, Status, UserId};
use tokio::sync::oneshot;

use super::roster::Roster;
use super::{Command, HubClosed, HubHandle};
use crate::rights::{Company, SessionKey};

/// Presence command of the registry.
pub(super) enum PresenceCommand {
    SetStatus {
        user_id: UserId,
        serial: u64,
        status: Status,
    },
    Voice {
        user_id: UserId,
        seat: Option<ChannelId>,
    },
    /// Whom this user sees in voice.
    Company {
        user_id: UserId,
        reply: oneshot::Sender<Company>,
    },
    /// Who speaks in this channel, to these sessions seated there.
    TellPresent {
        channel: ChannelId,
        sessions: Vec<SessionKey>,
        message: Box<ServerMessage>,
    },
    UsersFor {
        watcher: UserId,
        reply: oneshot::Sender<Vec<OnlineUser>>,
    },
    StatusSeen {
        target: UserId,
        watcher: UserId,
        reply: oneshot::Sender<Option<Status>>,
    },
}

pub(super) fn handle(roster: &mut Roster, command: PresenceCommand) {
    match command {
        PresenceCommand::SetStatus {
            user_id,
            serial,
            status,
        } => roster.set_status(user_id, serial, status),
        PresenceCommand::Voice { user_id, seat } => roster.set_seat(user_id, seat),
        PresenceCommand::Company { user_id, reply } => {
            // The requester may have given up.
            let _ = reply.send(roster.company_of(user_id));
        }
        PresenceCommand::TellPresent {
            channel,
            sessions,
            message,
        } => roster.tell_present(channel, &sessions, &message),
        PresenceCommand::UsersFor { watcher, reply } => {
            // The requester may have given up.
            let _ = reply.send(roster.users_for(watcher));
        }
        PresenceCommand::StatusSeen {
            target,
            watcher,
            reply,
        } => {
            // The requester may have given up.
            let _ = reply.send(roster.status_seen(target, watcher));
        }
    }
}

impl HubHandle {
    /// Status chosen by session `serial` of `user_id` (F284): the others
    /// learn what changes for them (`user_connected`, `user_disconnected`
    /// or `status_changed`). Ignored if that session is no longer the
    /// current one.
    pub(crate) async fn set_status(
        &self,
        user_id: UserId,
        serial: u64,
        status: Status,
    ) -> Result<(), HubClosed> {
        let command = PresenceCommand::SetStatus {
            user_id,
            serial,
            status,
        };
        self.send(Command::Presence(command)).await
    }

    /// `user_id` was seated in this voice channel, or left the voice (F286);
    /// sent by the voice task before `voice_joined` and after `voice_left`.
    pub(crate) async fn set_seat(
        &self,
        user_id: UserId,
        seat: Option<ChannelId>,
    ) -> Result<(), HubClosed> {
        let command = PresenceCommand::Voice { user_id, seat };
        self.send(Command::Presence(command)).await
    }

    /// Whom `user_id` sees in voice, for the jobs of the database that ask how
    /// well they know someone (F602).
    pub(crate) async fn company_of(&self, user_id: UserId) -> Result<Company, HubClosed> {
        let (reply, response) = oneshot::channel();
        let command = PresenceCommand::Company { user_id, reply };
        self.send(Command::Presence(command)).await?;
        response.await.map_err(|_| HubClosed)
    }

    /// Tells `message` to these very sessions, seated in this voice channel,
    /// as long as they see it (F171, F440).
    pub(crate) async fn tell_present(
        &self,
        channel: ChannelId,
        sessions: Vec<SessionKey>,
        message: ServerMessage,
    ) -> Result<(), HubClosed> {
        let command = PresenceCommand::TellPresent {
            channel,
            sessions,
            message: Box::new(message),
        };
        self.send(Command::Presence(command)).await
    }

    /// Online users that `watcher` sees, with the status shown to them
    /// (`view_refreshed`).
    pub(crate) async fn users_for(&self, watcher: UserId) -> Result<Vec<OnlineUser>, HubClosed> {
        let (reply, response) = oneshot::channel();
        let command = PresenceCommand::UsersFor { watcher, reply };
        self.send(Command::Presence(command)).await?;
        response.await.map_err(|_| HubClosed)
    }

    /// Status of `target` as `watcher` sees it; `None` when offline or
    /// hidden from `watcher`, the two being indistinguishable (F286).
    pub(crate) async fn status_seen(
        &self,
        target: UserId,
        watcher: UserId,
    ) -> Result<Option<Status>, HubClosed> {
        let (reply, response) = oneshot::channel();
        let command = PresenceCommand::StatusSeen {
            target,
            watcher,
            reply,
        };
        self.send(Command::Presence(command)).await?;
        response.await.map_err(|_| HubClosed)
    }
}
