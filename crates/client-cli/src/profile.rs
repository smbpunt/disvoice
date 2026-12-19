//! Own profile from the command line (F278, F285): change one's nickname,
//! choose one's status for a session. Only for this identity: the command
//! line never touches another member's profile.

use std::path::Path;
use std::time::Duration;

use anyhow::{Context, bail};
use clap::{Subcommand, ValueEnum};
use disvoice_client_core::Connection;
use disvoice_protocol::{ClientMessage, Nickname, ProfileRequest, ServerMessage, Status};

use crate::ServerArgs;
use crate::online::with_connection;

#[derive(Debug, Subcommand)]
pub(crate) enum ProfileCommand {
    /// Change son propre pseudo sur ce serveur (F278).
    SetNickname {
        /// Nouveau pseudo.
        nickname: String,
    },
}

/// Status given on the command line (F285). No "Invisible": the
/// connection opens "Online" and the status follows, so the others would
/// see the session arrive then leave (F286).
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub(crate) enum StatusArg {
    /// En ligne.
    Online,
    /// Absent.
    Away,
    /// Ne pas déranger.
    DoNotDisturb,
}

impl From<StatusArg> for Status {
    fn from(status: StatusArg) -> Self {
        match status {
            StatusArg::Online => Status::Online,
            StatusArg::Away => Status::Away,
            StatusArg::DoNotDisturb => Status::DoNotDisturb,
        }
    }
}

/// Runs the subcommand on the server.
pub(crate) fn run(dir: &Path, server: &ServerArgs, command: ProfileCommand) -> anyhow::Result<()> {
    with_connection(dir, server, |mut connection| async move {
        match command {
            ProfileCommand::SetNickname { nickname } => {
                let nickname = Nickname::new(nickname).context("invalid nickname")?;
                let user_id = connection.welcome().user_id;
                let request = ProfileRequest::SetNickname { user_id, nickname };
                ask(&mut connection, ClientMessage::Profile(request)).await?;
            }
        }
        println!("Fait.");
        Ok(connection)
    })
}

/// Sends the status chosen for this session, if it is not the one of the
/// connection ("Online"); the messages read before its `ack`.
pub(crate) async fn send_status(
    connection: &mut Connection,
    status: StatusArg,
) -> anyhow::Result<Vec<ServerMessage>> {
    if status == StatusArg::Online {
        return Ok(Vec::new());
    }
    let request = ProfileRequest::SetStatus {
        status: status.into(),
    };
    ask(connection, ClientMessage::Profile(request)).await
}

/// Longest wait for the answer to a request.
const ANSWER_WAIT: Duration = Duration::from_secs(15);

/// Sends a request and reads until its `ack`, at most [`ANSWER_WAIT`]; a
/// refusal or a silent server is an error. The messages read meanwhile
/// are returned, in order.
async fn ask(
    connection: &mut Connection,
    message: ClientMessage,
) -> anyhow::Result<Vec<ServerMessage>> {
    let id = connection.send(message).await?;
    let deadline = tokio::time::Instant::now() + ANSWER_WAIT;
    let mut before = Vec::new();
    loop {
        let Ok(message) = tokio::time::timeout_at(deadline, connection.next_message()).await else {
            bail!(
                "no answer from the server within {} s",
                ANSWER_WAIT.as_secs()
            );
        };
        match message.context("connection interrupted")? {
            ServerMessage::Ack { request_id } if request_id == id => return Ok(before),
            ServerMessage::Error {
                request_id: Some(request_id),
                error,
            } if request_id == id => bail!("refused by the server: {error:?}"),
            other => before.push(other),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_status_reaches_the_protocol() {
        let all = [
            (StatusArg::Online, Status::Online),
            (StatusArg::Away, Status::Away),
            (StatusArg::DoNotDisturb, Status::DoNotDisturb),
        ];
        for (arg, status) in all {
            assert_eq!(Status::from(arg), status);
        }
        assert!(
            StatusArg::from_str("invisible", false).is_err(),
            "a connection opened online cannot hide"
        );
        let parsed = StatusArg::from_str("do-not-disturb", false).unwrap();
        assert_eq!(Status::from(parsed), Status::DoNotDisturb);
    }
}
