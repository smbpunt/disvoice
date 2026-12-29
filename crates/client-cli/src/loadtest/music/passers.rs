//! People who come and go (T218): from one channel to the next, each time once
//! they heard some seconds of music. Each arrival opens a WebRTC session,
//! and renegotiates the tracks of the ten others.

use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{Context, bail};
use disvoice_client_core::{Connection, VoiceSession};
use disvoice_protocol::{ChannelId, ServerMessage};
use tokio::sync::watch;

use super::{is_music, with_music};
use crate::loadtest::client::{ClientShared, connect_as};

/// How long someone stays once the music is heard. The offers of the server
/// grow with each arrival, up to `MAX_SDP_CHARS`: about eighty of them in a
/// channel, that a test of ten minutes must not reach.
const STAY: Duration = Duration::from_secs(4);

/// Longest wait for the first sound: beyond, there will be none.
const PATIENCE: Duration = Duration::from_secs(20);

/// Goes from channel to channel until `stopped`; the wait of each arrival for
/// its first sound.
pub(super) async fn run(
    index: usize,
    channels: Vec<ChannelId>,
    shared: Arc<ClientShared>,
    stopped: watch::Receiver<bool>,
) -> anyhow::Result<Vec<Duration>> {
    let mut connection = connect_as(&shared, &format!("passe-{index}")).await?;
    let mut waits = Vec::new();
    for channel in channels.iter().cycle().skip(index) {
        if *stopped.borrow() {
            break;
        }
        let start = Instant::now();
        let mut session = VoiceSession::join(&mut connection, *channel).await?;
        let first = async {
            answered(&mut connection, &session).await?;
            listen(&mut connection, &mut session, |music| music).await
        };
        let first = tokio::time::timeout(PATIENCE, first).await;
        first.with_context(|| format!("no music in channel {channel}"))??;
        waits.push(start.elapsed());
        let stay = listen(&mut connection, &mut session, |_| false);
        if let Ok(ended) = tokio::time::timeout(STAY, stay).await {
            ended?;
        }
        session.close().await;
    }
    // End of test: a failed close changes nothing.
    let _ = connection.close().await;
    Ok(waits)
}

/// Waits until the server answers the offer of this session. An offer that
/// comes before is for the one just left, which someone else's arrival was
/// changing: this session cannot take it.
async fn answered(connection: &mut Connection, session: &VoiceSession) -> anyhow::Result<()> {
    loop {
        let message = receive(connection).await?;
        if matches!(message, ServerMessage::SdpOffer { .. }) {
            continue;
        }
        session.handle_server_message(&message).await?;
        if matches!(message, ServerMessage::SdpAnswer { .. }) {
            return Ok(());
        }
    }
}

/// Next message, the track of the music being that of a member.
async fn receive(connection: &mut Connection) -> anyhow::Result<ServerMessage> {
    let message = connection
        .next_message()
        .await
        .context("connection interrupted")?;
    if let ServerMessage::Disconnected { reason } = message {
        bail!("disconnected: {reason:?}");
    }
    Ok(with_music(&message)?.into_owned())
}

/// Listens until a frame satisfies `done`, told whether it is music.
async fn listen(
    connection: &mut Connection,
    session: &mut VoiceSession,
    done: impl Fn(bool) -> bool,
) -> anyhow::Result<()> {
    loop {
        tokio::select! {
            message = receive(connection) => {
                let message = message?;
                if let Some(reply) = session.handle_server_message(&message).await? {
                    connection.send(reply).await?;
                }
            }
            frame = session.next_frame() => {
                let frame = frame.context("voice session closed")?;
                if done(is_music(frame.user_id)) {
                    return Ok(());
                }
            }
        }
    }
}
