//! Connection for a one-shot command: identity and known servers are read
//! synchronously, then the connection runs in a Tokio runtime.

use std::future::Future;
use std::path::Path;

use anyhow::Context;
use disvoice_client_core::{ConnectRequest, Connection, KnownServers, connect};
use disvoice_protocol::{Id, Nickname, ServerPassword};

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
