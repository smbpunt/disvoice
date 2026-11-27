//! Canaux du test de charge : un admin crée les canaux « charge-1… » qui
//! manquent ; sans droits d'admin, le test prend les premiers canaux
//! vocaux existants (canaux initiaux du fichier de configuration).

use anyhow::{Context, bail};
use disvoice_client_core::{
    ConnectRequest, Connection, Identity, KnownServers, ServerState, connect,
};
use disvoice_protocol::{AdminToken, Bitrate, ChannelId, ChannelName, ChannelType, Role};

use super::LoadtestArgs;

/// Canal vocal du test.
#[derive(Debug, Clone, Copy)]
pub(super) struct TestChannel {
    pub(super) id: ChannelId,
    pub(super) bitrate: Bitrate,
}

/// Se connecte en admin, prépare les canaux, puis se déconnecte (pour ne
/// pas occuper une place du maximum d'utilisateurs).
pub(super) async fn prepare_channels(
    request: &ConnectRequest,
    identity: &Identity,
    known: &mut KnownServers,
    args: &LoadtestArgs,
) -> anyhow::Result<Vec<TestChannel>> {
    let mut connection = connect(request, identity, known)
        .await
        .map_err(|error| crate::explain(error, &request.address))?;
    if let Some(token) = &args.admin_token {
        let token = AdminToken::from_hex(token).context("jeton admin invalide")?;
        connection
            .redeem_admin_token(token)
            .await
            .context("jeton admin refusé")?;
    }
    let mut state = ServerState::from_welcome(connection.welcome());
    let channels = if connection.welcome().role == Role::Admin {
        create_missing(&mut connection, &mut state, args.channels).await?
    } else {
        existing_voice_channels(&state, args.channels)?
    };
    connection.close().await?;
    Ok(channels)
}

/// Nom du canal numéro `index` (à partir de 1).
fn channel_name(index: usize) -> anyhow::Result<ChannelName> {
    Ok(ChannelName::new(format!("charge-{index}"))?)
}

/// Crée les canaux « charge-k » absents et attend qu'ils apparaissent.
async fn create_missing(
    connection: &mut Connection,
    state: &mut ServerState,
    count: usize,
) -> anyhow::Result<Vec<TestChannel>> {
    let names = (1..=count)
        .map(channel_name)
        .collect::<anyhow::Result<Vec<_>>>()?;
    for name in &names {
        if find(state, name).is_none() {
            connection
                .create_channel(None, name.clone(), ChannelType::Voice)
                .await
                .with_context(|| format!("création du canal {name}"))?;
        }
    }
    while names.iter().any(|name| find(state, name).is_none()) {
        let message = connection.next_message().await?;
        state.apply(&message);
    }
    names
        .iter()
        .map(|name| find(state, name).context("canal disparu"))
        .collect()
}

fn find(state: &ServerState, name: &ChannelName) -> Option<TestChannel> {
    let channel = state
        .channels()
        .iter()
        .find(|channel| channel.name == *name)?;
    let bitrate = state.channel_bitrate(channel.id)?;
    Some(TestChannel {
        id: channel.id,
        bitrate,
    })
}

/// Sans droits d'admin : les `count` premiers canaux vocaux du serveur.
fn existing_voice_channels(state: &ServerState, count: usize) -> anyhow::Result<Vec<TestChannel>> {
    let channels: Vec<TestChannel> = state
        .channels()
        .iter()
        .filter_map(|channel| {
            let bitrate = state.channel_bitrate(channel.id)?;
            Some(TestChannel {
                id: channel.id,
                bitrate,
            })
        })
        .take(count)
        .collect();
    if channels.len() < count {
        bail!(
            "{count} canaux vocaux demandés, {} sur le serveur : mettre la clé de \
             `disvoice-cli identity show` dans `admins`, ou passer --admin-token",
            channels.len()
        );
    }
    Ok(channels)
}
