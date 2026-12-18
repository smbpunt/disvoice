//! File tokens of the sessions (F231), held by the registry.

use disvoice_protocol::{FileToken, UserId};
use tokio::sync::oneshot;

use super::roster::{FileSession, Roster};
use super::{Command, HubClosed, HubHandle};

/// File tokens of the sessions (F231).
pub(super) enum FileCommand {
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

pub(super) fn handle(roster: &mut Roster, command: FileCommand) {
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

impl HubHandle {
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
}
