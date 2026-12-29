//! An admin who never leaves the queues alone (F548): five times a second, an
//! entry of the longest one changes its place, which everyone in its channel
//! is told; every few seconds, the piece of another channel jumps.

use std::time::{Duration, Instant};

use anyhow::Context;
use disvoice_client_core::{ConnectRequest, Connection, Identity, KnownServers, connect};
use disvoice_protocol::{
    ChannelId, ClientMessage, CurrentPlayback, PlaybackAction, PlaybackEvent, PlaybackMedia,
    PlaybackPosition, PlaybackQueue, PlaybackRequest, PlaybackState, ServerMessage,
};
use tokio::sync::watch;

/// Between two changes of the long queue: half of what the server takes from
/// a session.
const CHANGE: Duration = Duration::from_millis(200);

/// Before the first change: the queue comes in several messages.
const LEARNED: Duration = Duration::from_secs(1);

/// Between two jumps.
const JUMP: Duration = Duration::from_secs(7);

/// How far a jump goes: less than what is ready.
const FORWARD: Duration = Duration::from_secs(8);

/// No jump this close to the end: it would be another piece.
const NEAR_END: Duration = Duration::from_secs(12);

/// What was done.
#[derive(Debug, Default, Clone, Copy)]
pub(super) struct Changes {
    pub(super) moved: u64,
    pub(super) jumped: u64,
    /// Requests that the server refused.
    pub(super) refused: u64,
    /// Entries of the long queue when it changed, at the least: the one that
    /// plays included.
    pub(super) shortest: Option<usize>,
}

/// What the admin knows of the music.
struct Conductor {
    connection: Connection,
    /// Channel whose queue changes, and what waits there.
    long: ChannelId,
    queue: PlaybackQueue,
    /// Channel whose piece jumps, what plays there, and since when.
    jumping: ChannelId,
    playing: Option<(CurrentPlayback, Instant)>,
    changes: Changes,
}

/// Acts until `stopped`.
pub(super) async fn run(
    (request, identity, mut known): (ConnectRequest, Identity, KnownServers),
    channels: Vec<ChannelId>,
    mut stopped: watch::Receiver<bool>,
) -> anyhow::Result<Changes> {
    let long = *channels.first().context("no channel")?;
    let mut conductor = Conductor {
        connection: connect(&request, &identity, &mut known).await?,
        long,
        queue: PlaybackQueue::default(),
        jumping: channels.get(1).copied().unwrap_or(long),
        playing: None,
        changes: Changes::default(),
    };
    for channel_id in [conductor.long, conductor.jumping] {
        conductor
            .ask(PlaybackRequest::FetchPlayback { channel_id })
            .await?;
    }
    let now = tokio::time::Instant::now();
    let mut changes = tokio::time::interval_at(now + LEARNED, CHANGE);
    let mut jumps = tokio::time::interval_at(now + JUMP, JUMP);
    loop {
        tokio::select! {
            _ = stopped.changed() => break,
            message = conductor.connection.next_message() => conductor.learn(message?),
            _ = changes.tick() => conductor.change().await?,
            _ = jumps.tick() => conductor.jump().await?,
        }
    }
    // End of test: a failed close changes nothing.
    let _ = conductor.connection.close().await;
    Ok(conductor.changes)
}

impl Conductor {
    fn learn(&mut self, message: ServerMessage) {
        if let ServerMessage::Playback(PlaybackEvent::PlaybackQueueChanged {
            channel_id,
            media: PlaybackMedia::Music,
            change,
        }) = message
        {
            if channel_id == self.long {
                self.queue = std::mem::take(&mut self.queue).changed(change);
            }
        } else if let ServerMessage::Playback(PlaybackEvent::PlaybackChanged {
            channel_id,
            media: PlaybackMedia::Music,
            current,
        }) = message
        {
            if channel_id == self.jumping {
                self.playing = current.map(|current| (current, Instant::now()));
            }
        } else if let ServerMessage::Error { .. } = message {
            self.changes.refused += 1;
        }
    }

    /// The last entry comes right before the second one: the next piece stays
    /// the same.
    async fn change(&mut self) -> anyhow::Result<()> {
        let entries = self.queue.as_slice();
        let (Some(second), Some(last)) = (entries.get(1), entries.last()) else {
            return Ok(());
        };
        if entries.len() < 3 {
            return Ok(());
        }
        let (entry_id, before) = (last.entry_id, Some(second.entry_id));
        let shortest = self.changes.shortest.unwrap_or(usize::MAX);
        self.changes.shortest = Some(shortest.min(entries.len() + 1));
        self.changes.moved += 1;
        self.ask(PlaybackRequest::MovePlaybackEntry { entry_id, before })
            .await
    }

    async fn jump(&mut self) -> anyhow::Result<()> {
        let Some((current, since)) = &self.playing else {
            return Ok(());
        };
        let position = Duration::from_millis(current.clock.position_ms.get()) + since.elapsed();
        let to = position + FORWARD;
        let length = current.entry.duration_ms.map_or(0, |length| length.get());
        let plays = current.clock.state == PlaybackState::Playing;
        if !plays || to + NEAR_END > Duration::from_millis(length) {
            return Ok(());
        }
        let position_ms = PlaybackPosition::new(u64::try_from(to.as_millis())?)?;
        let entry_id = current.entry.entry_id;
        let action = PlaybackAction::Seek { position_ms };
        self.changes.jumped += 1;
        self.ask(PlaybackRequest::ControlPlayback { entry_id, action })
            .await
    }

    async fn ask(&mut self, request: PlaybackRequest) -> anyhow::Result<()> {
        self.connection
            .send(ClientMessage::Playback(request))
            .await?;
        Ok(())
    }
}
