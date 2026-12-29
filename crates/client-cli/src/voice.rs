//! `voice` subcommand: joins a voice channel, sends fake Opus frames every
//! 20 ms and counts what is received, per speaker; can also announce a
//! screen share, without media (F117, F120).

use std::path::Path;
use std::time::Duration;

use anyhow::{Context, bail};
use disvoice_client_core::{
    ConnectRequest, Connection, KnownServers, OutgoingFrame, ServerState, VoiceFrame, VoiceSession,
    connect,
};
use disvoice_protocol::{
    Bitrate, ChannelId, ChannelInfo, ChannelKind, Nickname, ServerMessage, ServerPassword,
    ShareAudio, ShareSource,
};

use super::synthetic::{self, Header, Tally};
use super::{ServerArgs, explain, load_identity};

/// Arguments de `disvoice-cli voice`.
#[derive(Debug, clap::Args)]
pub(crate) struct VoiceArgs {
    #[command(flatten)]
    server: ServerArgs,
    /// Canal vocal : identifiant ou nom.
    #[arg(long)]
    channel: String,
    /// Durée de présence dans le canal, en secondes.
    #[arg(long, default_value_t = 10)]
    seconds: u64,
    /// Écoute seulement, sans émettre.
    #[arg(long)]
    listen_only: bool,
    /// Annonce un partage d'écran une fois dans le canal, sans média.
    #[arg(long)]
    share: Option<ShareArg>,
}

/// Announced share, as an argument.
#[derive(Debug, Clone, Copy, clap::ValueEnum)]
pub(crate) enum ShareArg {
    /// Écran entier, avec le son.
    Screen,
    /// Une fenêtre, avec le son.
    Window,
    /// Écran entier, sans son.
    Silent,
}

impl ShareArg {
    fn announced(self) -> (ShareSource, ShareAudio) {
        match self {
            ShareArg::Screen => (ShareSource::Screen, ShareAudio::WithAudio),
            ShareArg::Window => (ShareSource::Window, ShareAudio::WithAudio),
            ShareArg::Silent => (ShareSource::Screen, ShareAudio::Silent),
        }
    }
}

/// Runs the subcommand.
pub(crate) fn run(dir: &Path, args: VoiceArgs) -> anyhow::Result<()> {
    let identity = load_identity(dir)?;
    let mut known = KnownServers::load(dir)?;
    let request = ConnectRequest {
        address: args.server.address.parse().context("invalid address")?,
        nickname: Nickname::new(args.server.nickname.as_str()).context("invalid nickname")?,
        password: args
            .server
            .password
            .as_deref()
            .map(ServerPassword::new)
            .transpose()
            .context("invalid password")?,
    };
    let runtime = tokio::runtime::Runtime::new()?;
    runtime.block_on(async {
        let mut connection = match connect(&request, &identity, &mut known).await {
            Ok(connection) => connection,
            Err(error) => return Err(explain(error, &request.address)),
        };
        let tally = speak(&mut connection, &args).await?;
        print_tally(&tally);
        connection.close().await?;
        Ok(())
    })
}

/// The channel of this identifier, or else of this name. Several may share a
/// name: a `preferred` one comes first.
pub(crate) fn named<'a>(
    state: &'a ServerState,
    wanted: &str,
    preferred: impl Fn(&ChannelInfo) -> bool,
) -> anyhow::Result<&'a ChannelInfo> {
    let channels = state.channels();
    let of_name = || channels.iter().filter(|one| one.name.as_str() == wanted);
    channels
        .iter()
        .find(|one| one.id.to_string() == wanted)
        .or_else(|| of_name().find(|one| preferred(one)))
        .or_else(|| of_name().next())
        .with_context(|| format!("channel « {wanted} » not found"))
}

/// Finds the voice channel by identifier or name; also returns its bitrate.
pub(crate) fn find_channel(
    state: &ServerState,
    wanted: &str,
) -> anyhow::Result<(ChannelId, Bitrate)> {
    let voice = |channel: &ChannelInfo| matches!(channel.kind, ChannelKind::Voice { .. });
    let channel = named(state, wanted, voice)?;
    match state.channel_bitrate(channel.id) {
        Some(bitrate) => Ok((channel.id, bitrate)),
        None => bail!("« {wanted} » is not a voice channel"),
    }
}

/// Stays in the channel for the requested time: signalling, sending, receiving.
async fn speak(connection: &mut Connection, args: &VoiceArgs) -> anyhow::Result<Tally> {
    let mut state = ServerState::from_welcome(connection.welcome());
    let (channel, bitrate) = find_channel(&state, &args.channel)?;
    let me = state.user_id();
    let mut session = VoiceSession::join(connection, channel).await?;
    println!("Canal {channel} rejoint, débit {} kbit/s", bitrate.kbps());
    if let Some(share) = args.share {
        let (source, audio) = share.announced();
        connection
            .send(disvoice_protocol::ClientMessage::StartShare { source, audio })
            .await?;
        println!("Partage annoncé ({source:?}, {audio:?})");
    }
    let mut tally = Tally::default();
    let mut sequence = 0u64;
    let mut ticker = tokio::time::interval(Duration::from_millis(20));
    let end = tokio::time::sleep(Duration::from_secs(args.seconds));
    tokio::pin!(end);
    loop {
        tokio::select! {
            () = &mut end => break,
            _ = ticker.tick(), if !args.listen_only => {
                // The bitrate follows the channel's, even if it changes meanwhile.
                let size = synthetic::frame_bytes(state.active_bitrate().unwrap_or(bitrate));
                let header = Header { sender: me.get(), sequence, sent_at_us: synthetic::now_us() };
                let frame = OutgoingFrame { sequence, payload: synthetic::encode(header, size) };
                sequence += 1;
                // Frame dropped if the queue is full, as in live use.
                let _ = session.send_frame(frame);
            }
            message = connection.next_message() => {
                let message = message.context("connection interrupted")?;
                on_message(connection, &session, &mut state, &message).await?;
            }
            frame = session.next_frame() => {
                let frame = frame.context("voice session closed")?;
                // The music is nobody's voice.
                if let VoiceFrame::Member(frame) = frame {
                    tally.record(frame.user_id, &frame.payload, synthetic::now_us());
                }
            }
        }
    }
    println!("Trames émises : {sequence}");
    session.close().await;
    Ok(tally)
}

async fn on_message(
    connection: &mut Connection,
    session: &VoiceSession,
    state: &mut ServerState,
    message: &ServerMessage,
) -> anyhow::Result<()> {
    state.apply(message);
    if let Some(reply) = session.handle_server_message(message).await? {
        connection.send(reply).await?;
    }
    // Only a few messages are printed; the state tracks the others.
    if let ServerMessage::VoiceJoined {
        user_id,
        channel_id,
        ..
    } = message
    {
        println!("{user_id} a rejoint le canal {channel_id}");
    } else if let ServerMessage::ShareStarted { share } = message {
        println!(
            "{} partage dans le canal {}",
            share.user_id, share.channel_id
        );
    } else if let ServerMessage::ShareStopped {
        user_id, reason, ..
    } = message
    {
        println!("partage de {user_id} arrêté : {reason:?}");
    } else if let ServerMessage::ServerMuteChanged { user_id, state } = message {
        println!("micro de {user_id} : {state:?}");
    } else if let ServerMessage::VoiceLeft {
        user_id,
        channel_id,
        ..
    } = message
    {
        println!("{user_id} a quitté le canal {channel_id}");
    } else if let ServerMessage::Error { error, .. } = message {
        println!("refusé : {error:?}");
    } else if let ServerMessage::Disconnected { reason } = message {
        bail!("disconnected by the server: {reason:?}");
    }
    Ok(())
}

fn print_tally(tally: &Tally) {
    println!("Reçu, par locuteur :");
    for (speaker, stats) in tally.speakers() {
        let delay = stats
            .mean_delay_ms()
            .map_or_else(|| "?".to_owned(), |ms| format!("{ms} ms"));
        println!(
            "  {speaker} : {} trames, {} manquantes, {} mal attribuées, délai moyen {delay}",
            stats.frames, stats.missing, stats.misattributed
        );
    }
}
