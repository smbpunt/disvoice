//! Music during the load test (`loadtest --music`, F544 and F548): every
//! channel plays a playlist read by a fake music program, that this tool
//! holds itself: nothing reaches YouTube.
//!
//! - `program`: the fake program; `sound`: its frames, which say what they are.
//! - `conductor`: an admin who changes a queue of 200 entries and jumps in a
//!   piece, all along the measurement.
//! - `passers`: people who come and go, and time their first sound.
//! - `heard`: what each client received, and what it is worth.
//! - `report`: the figures and their limits.

mod conductor;
mod heard;
mod key;
mod passers;
mod program;
mod report;
mod sound;

use std::borrow::Cow;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use anyhow::Context;
use disvoice_client_core::{ConnectRequest, Connection, Identity, KnownServers, ServerAddress};
use disvoice_protocol::{
    ChannelId, ClientMessage, PlaybackMedia, PlaybackRequest, PlaybackTarget, PlaylistId,
    ServerMessage, TrackSource, UserId,
};
use tokio::sync::watch;
use tokio::task::JoinHandle;

use super::args::MusicArgs;
use super::client::{ClientPlan, ClientShared};
use super::setup::TestChannels;
use conductor::Changes;
pub(super) use heard::HeardMusic;
pub(super) use key::MusicKey;
pub(super) use report::{Summary, print, summarize};

/// Number under which the music goes through the voice session of the client,
/// which does not hear it yet (T224): its track is passed off as that of a
/// member who does not exist. The server knows nothing of it.
const MUSIC: u64 = 1 << 40;

/// Playlists launched in the first channel: two members, 100 entries each.
const LAUNCHERS_OF_THE_LONG_QUEUE: usize = 2;

/// The same message, the track of the music being that of [`MUSIC`].
pub(super) fn with_music(message: &ServerMessage) -> anyhow::Result<Cow<'_, ServerMessage>> {
    let ServerMessage::VoiceTrack {
        source: TrackSource::Music,
        mid,
    } = message
    else {
        return Ok(Cow::Borrowed(message));
    };
    let user_id = UserId::new(MUSIC)?;
    Ok(Cow::Owned(ServerMessage::VoiceTrack {
        source: TrackSource::Member { user_id },
        mid: mid.clone(),
    }))
}

/// Is this track the one of the music?
pub(super) fn is_music(user: UserId) -> bool {
    user.get() == MUSIC
}

/// Part of a client in the music, by its place in its channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum MusicPart {
    /// Launches a playlist as soon as it is in.
    Launches,
    /// Only hears it.
    Hears,
}

impl MusicPart {
    /// The first member of each channel launches a playlist; two of them in
    /// the first channel, whose queue is thus full.
    pub(super) fn of(channel: usize, place: usize) -> Self {
        let launchers = match channel {
            0 => LAUNCHERS_OF_THE_LONG_QUEUE,
            _ => 1,
        };
        if place < launchers {
            Self::Launches
        } else {
            Self::Hears
        }
    }
}

/// `start_playback` of the playlist of the program.
pub(super) async fn launch(connection: &mut Connection, text: ChannelId) -> anyhow::Result<()> {
    let target = PlaybackTarget::Playlist {
        playlist_id: PlaylistId::new("PL-charge")?,
    };
    let request = PlaybackRequest::StartPlayback {
        text_channel_id: text,
        media: PlaybackMedia::Music,
        target,
    };
    connection.send(ClientMessage::Playback(request)).await?;
    Ok(())
}

/// The fake program, connected as long as it is kept.
pub(super) struct MusicProgram(JoinHandle<anyhow::Result<()>>);

impl MusicProgram {
    /// Connects it with the key of `dir`, which the server must have declared.
    pub(super) async fn start(
        args: &MusicArgs,
        address: &ServerAddress,
        key: &MusicKey,
    ) -> anyhow::Result<Self> {
        let program = program::Program::connect(address, key, args.piece_seconds).await;
        let program = program.with_context(|| {
            let public = key.public().to_hex();
            format!("music program (key to declare: `[playback] companion_key = \"{public}\"`)")
        })?;
        Ok(Self(tokio::spawn(program.serve())))
    }

    /// Ends it; the error, if the server sent it away before.
    pub(super) async fn stop(self) -> anyhow::Result<()> {
        if self.0.is_finished() {
            return self.0.await?.context("music program sent away");
        }
        self.0.abort();
        Ok(())
    }
}

/// Everything that happens around the music during the measurement.
pub(super) struct Bustle {
    stop: watch::Sender<bool>,
    conductor: JoinHandle<anyhow::Result<Changes>>,
    passers: Vec<JoinHandle<anyhow::Result<Vec<Duration>>>>,
}

/// What came of it.
#[derive(Debug, Default)]
pub(super) struct BustleResult {
    changes: Changes,
    /// Wait of each arrival for its first sound.
    first_sounds: Vec<Duration>,
}

impl Bustle {
    /// The admin and the passers start.
    pub(super) fn start(
        args: &MusicArgs,
        admin: (ConnectRequest, Identity, KnownServers),
        channels: &TestChannels,
        shared: &Arc<ClientShared>,
    ) -> Self {
        let (stop, stopped) = watch::channel(false);
        let voice: Vec<ChannelId> = channels.voice.iter().map(|channel| channel.id).collect();
        let conductor = conductor::run(admin, voice.clone(), stopped.clone());
        let passer = |index| {
            let run = passers::run(index, voice.clone(), Arc::clone(shared), stopped.clone());
            tokio::spawn(run)
        };
        Self {
            stop,
            conductor: tokio::spawn(conductor),
            passers: (0..args.passers).map(passer).collect(),
        }
    }

    /// Ends them.
    pub(super) async fn finish(self) -> anyhow::Result<BustleResult> {
        self.stop.send_replace(true);
        let mut first_sounds = Vec::new();
        for passer in self.passers {
            first_sounds.extend(passer.await?.context("someone who comes and goes")?);
        }
        Ok(BustleResult {
            changes: self.conductor.await?.context("admin of the queues")?,
            first_sounds,
        })
    }
}

/// Does this client launch a playlist?
pub(super) async fn after_join(
    plan: &ClientPlan,
    shared: &ClientShared,
    connection: &mut Connection,
) -> anyhow::Result<()> {
    match (shared.music_from, plan.music) {
        (Some(text), MusicPart::Launches) => launch(connection, text).await,
        (Some(_), MusicPart::Hears) | (None, _) => Ok(()),
    }
}

/// Key of the program, kept with the identity of this tool: the same at each
/// run, for a server to declare it.
pub(super) fn key(args: &MusicArgs, dir: &Path) -> anyhow::Result<Option<MusicKey>> {
    args.music
        .then(|| MusicKey::load_or_create(dir))
        .transpose()
}
