//! Load test channels: an admin creates the missing « charge-1… » channels;
//! without admin rights, the test takes the first existing voice channels
//! (initial channels of the configuration file).

use anyhow::{Context, bail};
use disvoice_client_core::{
    ConnectRequest, Connection, Identity, KnownServers, ServerState, connect,
};
use disvoice_protocol::{AdminToken, Bitrate, ChannelId, ChannelName, ChannelType, Role};

use super::LoadtestArgs;

/// Voice channel of the test.
#[derive(Debug, Clone, Copy)]
pub(super) struct TestChannel {
    pub(super) id: ChannelId,
    pub(super) bitrate: Bitrate,
}

/// Connects as admin, prepares the channels, then disconnects (so as not to
/// take one of the maximum user slots).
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
        let token = AdminToken::from_hex(token).context("invalid admin token")?;
        connection
            .redeem_admin_token(token)
            .await
            .context("admin token rejected")?;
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

/// Name of channel number `index` (starting at 1).
fn channel_name(index: usize) -> anyhow::Result<ChannelName> {
    Ok(ChannelName::new(format!("charge-{index}"))?)
}

/// Creates the missing « charge-k » channels and waits for them to appear.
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
                .with_context(|| format!("creating channel {name}"))?;
        }
    }
    while names.iter().any(|name| find(state, name).is_none()) {
        let message = connection.next_message().await?;
        state.apply(&message);
    }
    names
        .iter()
        .map(|name| find(state, name).context("channel vanished"))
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

/// Without admin rights: the first `count` voice channels of the server.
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
            "{count} voice channels requested, {} on the server: put the key from \
             `disvoice-cli identity show` in `admins`, or pass --admin-token",
            channels.len()
        );
    }
    Ok(channels)
}
