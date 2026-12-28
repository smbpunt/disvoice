//! `playback` subcommand: launches a YouTube video by its link in a voice
//! channel and controls what plays there (F515, F522 to F525). The command
//! line shows no video: it never says that it watches, so a video launched
//! from here waits for somebody to watch it (F534).

use std::path::Path;
use std::time::Duration;

use anyhow::{Context, anyhow, bail};
use disvoice_client_core::{Connection, ServerState};
use disvoice_protocol::{
    ChannelId, ChannelKind, ClientMessage, PlaybackAction, PlaybackEvent, PlaybackMedia,
    PlaybackPosition, PlaybackRequest, PlaybackSpeed, PlaybackTarget, RequestId, Role, SelfVoice,
    ServerMessage, VideoId, YoutubeLink,
};
use tokio::time::Instant;

use crate::ServerArgs;
use crate::online::{ANSWER_WAIT, ask, with_connection};
use crate::voice::{find_channel, named};

mod args;
mod show;
mod told;

pub(crate) use args::PlaybackCommand;
use args::VoiceChannel;
use told::Told;

/// Wait for the rest of a queue whose last page was full: its pages leave
/// together.
const NEXT_PAGE_WAIT: Duration = Duration::from_millis(500);

/// What is asked about a channel, once its name is known.
enum Order {
    Show,
    Pause,
    Resume,
    Seek(PlaybackPosition),
    Skip,
    Remove(usize),
    Speed(PlaybackSpeed),
    Stop,
    Clear,
}

/// Runs the subcommand on the server; what is written wrong is refused before
/// connecting.
pub(crate) fn run(dir: &Path, server: &ServerArgs, command: PlaybackCommand) -> anyhow::Result<()> {
    let (channel, order) = match command {
        PlaybackCommand::Play {
            channel,
            link,
            text,
            seconds,
        } => {
            let video = video_of(&link)?;
            return with_connection(dir, server, |mut connection| async move {
                play(&mut connection, &channel, text.as_deref(), video).await?;
                stay(&mut connection, Duration::from_secs(seconds)).await?;
                Ok(connection)
            });
        }
        PlaybackCommand::Queue(channel) => (channel, Order::Show),
        PlaybackCommand::Pause(channel) => (channel, Order::Pause),
        PlaybackCommand::Resume(channel) => (channel, Order::Resume),
        PlaybackCommand::Seek { channel, seconds } => {
            let position = seconds.checked_mul(1000).map(PlaybackPosition::new);
            let position = position.context("invalid position")?;
            (channel, Order::Seek(position.context("invalid position")?))
        }
        PlaybackCommand::Skip(channel) => (channel, Order::Skip),
        PlaybackCommand::Remove { channel, number } => (channel, Order::Remove(number)),
        PlaybackCommand::Speed { channel, speed } => (channel, Order::Speed(speed.into())),
        PlaybackCommand::Stop(channel) => (channel, Order::Stop),
        PlaybackCommand::Clear(channel) => (channel, Order::Clear),
    };
    with_connection(dir, server, |mut connection| async move {
        control(&mut connection, &channel, order).await?;
        Ok(connection)
    })
}

/// The video of a link; the command line searches and lists nothing.
fn video_of(link: &str) -> anyhow::Result<VideoId> {
    match YoutubeLink::parse(link) {
        Ok(YoutubeLink::Video(video)) => Ok(video),
        Ok(YoutubeLink::Playlist(_)) => bail!("a playlist: give the link of one video"),
        Err(refusal) => Err(anyhow!("not the link of a YouTube video: {refusal:?}")),
    }
}

async fn enter(connection: &mut Connection, channel_id: ChannelId) -> anyhow::Result<()> {
    let request = ClientMessage::JoinVoice {
        channel_id,
        self_voice: SelfVoice::Open,
    };
    ask(connection, request).await?;
    Ok(())
}

/// Joins the voice channel, launches and waits for what YouTube made of it.
async fn play(
    connection: &mut Connection,
    channel: &VoiceChannel,
    text: Option<&str>,
    video_id: VideoId,
) -> anyhow::Result<()> {
    let state = ServerState::from_welcome(connection.welcome());
    let (voice, _) = find_channel(&state, &channel.channel)?;
    let text_channel_id = match text {
        Some(wanted) => named(&state, wanted, |one| one.kind == ChannelKind::Text)?.id,
        None => voice,
    };
    enter(connection, voice).await?;
    let request = PlaybackRequest::StartPlayback {
        text_channel_id,
        media: PlaybackMedia::Video,
        target: PlaybackTarget::Video { video_id },
    };
    let id = connection.send(ClientMessage::Playback(request)).await?;
    outcome(connection, id).await
}

/// The `ack` of a launch is immediate, its outcome comes once YouTube has
/// answered.
async fn outcome(connection: &mut Connection, id: RequestId) -> anyhow::Result<()> {
    let deadline = Instant::now() + ANSWER_WAIT;
    loop {
        match next_before(connection, deadline).await? {
            ServerMessage::Error {
                request_id: Some(request_id),
                error,
            } if request_id == id => bail!("refused by the server: {error:?}"),
            ServerMessage::Playback(PlaybackEvent::PlaybackQueued {
                request_id,
                position,
                ..
            }) if request_id == id => {
                match position.get() {
                    0 => println!("Vidéo lancée."),
                    place => println!("Ajoutée à la file, place {place}."),
                }
                return Ok(());
            }
            ServerMessage::Playback(PlaybackEvent::PlaybackFailed { request_id, reason })
                if request_id == id =>
            {
                bail!("launch refused: {reason:?}")
            }
            _ => {}
        }
    }
}

async fn next_before(
    connection: &mut Connection,
    deadline: Instant,
) -> anyhow::Result<ServerMessage> {
    let Ok(message) = tokio::time::timeout_at(deadline, connection.next_message()).await else {
        bail!(
            "no answer from the server within {} s",
            ANSWER_WAIT.as_secs()
        );
    };
    message.context("connection interrupted")
}

/// Stays connected, so in the channel, for `time`.
async fn stay(connection: &mut Connection, time: Duration) -> anyhow::Result<()> {
    let end = tokio::time::sleep(time);
    tokio::pin!(end);
    loop {
        tokio::select! {
            () = &mut end => return Ok(()),
            message = connection.next_message() => {
                message.context("connection interrupted")?;
            }
        }
    }
}

async fn fetch(connection: &mut Connection, channel_id: ChannelId) -> anyhow::Result<Told> {
    let request = PlaybackRequest::FetchPlayback { channel_id };
    let id = connection.send(ClientMessage::Playback(request)).await?;
    let deadline = Instant::now() + ANSWER_WAIT;
    // The answer comes before or after what it is about.
    let (mut acked, mut told) = (false, Told::nothing(channel_id));
    let mut pages_end = None;
    loop {
        let message = if !(acked && told.whole()) {
            next_before(connection, deadline).await?
        } else if told.goes_on() {
            // Fixed once: what else the server says does not put it off.
            let end = *pages_end.get_or_insert_with(|| Instant::now() + NEXT_PAGE_WAIT);
            match tokio::time::timeout_at(end, connection.next_message()).await {
                Ok(message) => message.context("connection interrupted")?,
                Err(_) => return Ok(told),
            }
        } else {
            return Ok(told);
        };
        match message {
            ServerMessage::Ack { request_id } if request_id == id => acked = true,
            ServerMessage::Error {
                request_id: Some(request_id),
                error,
            } if request_id == id => bail!("refused by the server: {error:?}"),
            ServerMessage::Playback(event) => told.hear(event),
            _ => {}
        }
    }
}

/// Runs an order. A member joins the voice channel first, since only those in
/// it see the queue and control (F522); an admin acts from outside.
async fn control(
    connection: &mut Connection,
    channel: &VoiceChannel,
    order: Order,
) -> anyhow::Result<()> {
    let state = ServerState::from_welcome(connection.welcome());
    let (channel_id, _) = find_channel(&state, &channel.channel)?;
    match connection.welcome().role {
        Role::Member => enter(connection, channel_id).await?,
        Role::Admin => {}
    }
    if matches!(order, Order::Show) {
        show::print(&fetch(connection, channel_id).await?);
        return Ok(());
    }
    for request in requests_of(connection, channel_id, order).await? {
        ask(connection, ClientMessage::Playback(request)).await?;
    }
    println!("Fait.");
    Ok(())
}

/// The requests of an order, read from what plays when it needs it: `queue`
/// asks for nothing more, `stop` and `clear` are about the music and the
/// videos.
async fn requests_of(
    connection: &mut Connection,
    channel_id: ChannelId,
    order: Order,
) -> anyhow::Result<Vec<PlaybackRequest>> {
    let action: Box<dyn FnOnce(PlaybackPosition) -> PlaybackAction> = match order {
        Order::Show => return Ok(Vec::new()),
        Order::Stop => {
            let stop = |media| PlaybackRequest::StopPlayback { channel_id, media };
            return Ok(PlaybackMedia::ALL.map(stop).to_vec());
        }
        Order::Clear => {
            let clear = |media| PlaybackRequest::ClearPlaybackQueue { channel_id, media };
            return Ok(PlaybackMedia::ALL.map(clear).to_vec());
        }
        Order::Remove(number) => {
            let told = fetch(connection, channel_id).await?;
            let entry = number.checked_sub(1).and_then(|at| told.waiting().nth(at));
            let entry = entry.with_context(|| format!("no entry {number} in the queue"))?;
            return Ok(vec![PlaybackRequest::ControlPlayback {
                entry_id: entry.entry_id,
                action: PlaybackAction::Remove,
            }]);
        }
        Order::Pause => Box::new(|position_ms| PlaybackAction::Pause { position_ms }),
        Order::Resume => Box::new(|position_ms| PlaybackAction::Resume { position_ms }),
        Order::Seek(position_ms) => Box::new(move |_| PlaybackAction::Seek { position_ms }),
        Order::Skip => Box::new(|_| PlaybackAction::Skip),
        Order::Speed(speed) => Box::new(move |_| PlaybackAction::SetSpeed { speed }),
    };
    let told = fetch(connection, channel_id).await?;
    let current = told.current().next();
    let current = current.context("nothing plays in this channel")?;
    Ok(vec![PlaybackRequest::ControlPlayback {
        entry_id: current.entry.entry_id,
        action: action(current.clock.position_ms),
    }])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_link_of_one_video_is_launched() {
        let video = video_of("https://youtu.be/dQw4w9WgXcQ").unwrap();
        assert_eq!(video.as_str(), "dQw4w9WgXcQ");
        for wrong in [
            "https://www.youtube.com/playlist?list=PL123",
            "https://example.org/watch?v=dQw4w9WgXcQ",
            "a title",
        ] {
            assert!(video_of(wrong).is_err(), "{wrong}");
        }
    }
}
