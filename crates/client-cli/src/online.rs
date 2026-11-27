//! Connexion d'une commande ponctuelle : identité et serveurs connus lus en
//! synchrone, puis connexion dans un runtime Tokio.

use std::future::Future;
use std::path::Path;

use anyhow::Context;
use disvoice_client_core::{ConnectRequest, Connection, KnownServers, connect};
use disvoice_protocol::{Id, Nickname, ServerPassword};

use crate::{ServerArgs, explain, load_identity};

/// Se connecte, exécute `action` sur la connexion puis la ferme.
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
        address: server.address.parse().context("adresse invalide")?,
        nickname: Nickname::new(server.nickname.as_str()).context("pseudo invalide")?,
        password: server
            .password
            .as_deref()
            .map(ServerPassword::new)
            .transpose()
            .context("mot de passe invalide")?,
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

/// Identifiant saisi en ligne de commande.
pub(crate) fn id<M>(value: u64) -> anyhow::Result<Id<M>> {
    Id::new(value).context("identifiant invalide")
}
