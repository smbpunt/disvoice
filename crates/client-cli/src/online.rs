//! Connection for a one-shot command: identity and known servers are read
//! synchronously, then the connection runs in a Tokio runtime.

use std::future::Future;
use std::path::Path;
use std::time::Duration;

use anyhow::{Context, bail};
use disvoice_client_core::{ConnectRequest, Connection, KnownServers, connect};
use disvoice_protocol::{ClientMessage, ErrorCode, Id, Nickname, ServerMessage, ServerPassword};

use crate::{ServerArgs, explain, load_identity};

/// Connects, runs `action` on the connection, then closes it.
pub(crate) fn with_connection<F, Fut>(
    dir: &Path,
    server: &ServerArgs,
    action: F,
) -> anyhow::Result<()>
where
    F: FnOnce(Connection) -> Fut,
    Fut: Future<Output = anyhow::Result<Connection>>,
{
    let identity = load_identity(dir)?;
    let mut known = KnownServers::load(dir)?;
    let request = ConnectRequest {
        address: server.address.parse().context("invalid address")?,
        nickname: Nickname::new(server.nickname.as_str()).context("invalid nickname")?,
        password: server
            .password
            .as_deref()
            .map(ServerPassword::new)
            .transpose()
            .context("invalid password")?,
    };
    let runtime = tokio::runtime::Runtime::new()?;
    runtime.block_on(async {
        let connection = connect(&request, &identity, &mut known)
            .await
            .map_err(|error| explain(error, &request.address))?;
        let connection = action(connection).await?;
        connection.close().await?;
        Ok(())
    })
}

/// Identifier given on the command line.
pub(crate) fn id<M>(value: u64) -> anyhow::Result<Id<M>> {
    Id::new(value).context("invalid identifier")
}

/// Refusal of a request by the server.
#[derive(Debug, thiserror::Error)]
#[error("refused by the server: {0:?}")]
pub(crate) struct Refused(pub(crate) ErrorCode);

/// Longest wait for the answer to a request.
pub(crate) const ANSWER_WAIT: Duration = Duration::from_secs(15);

/// Sends a request and reads until its `ack`, at most [`ANSWER_WAIT`]; a
/// refusal ([`Refused`]) or a silent server is an error. The messages read meanwhile
/// are returned, in order.
pub(crate) async fn ask(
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
            } if request_id == id => return Err(Refused(error).into()),
            other => before.push(other),
        }
    }
}
