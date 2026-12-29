//! Access to the playback task: from the voice task, which signals the seats
//! and what is heard of the music without waiting, and from the WebSocket sessions, one command per request.

use std::collections::HashSet;

use disvoice_protocol::{
    ChannelId, ChannelPlayback, ErrorCode, MessageId, Nickname, PlaybackAction, PlaybackCount,
    PlaybackDuration, PlaybackEntry, PlaybackEntryId, PlaybackMedia, PlaybackPosition,
    PlaybackRequester, PlaylistId, PreviewTitle, QueuePlace, Role, UserId, VideoId,
};
use tokio::sync::{mpsc, oneshot};

use super::channels::AddRefusal;
use super::reports::Finding;
use crate::music::sound::Supply;
use crate::voice::{Participant, SoundReport, VoiceEvent};

/// The music, or the videos, of a voice channel: each has its queue and its
/// clock, and does without the other (F521).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct Deck {
    pub(crate) channel: ChannelId,
    pub(crate) media: PlaybackMedia,
}

impl Deck {
    /// The music of this channel.
    pub(super) fn music(channel: ChannelId) -> Self {
        Self {
            channel,
            media: PlaybackMedia::Music,
        }
    }

    /// Those of this channel, in the order they are told.
    pub(super) fn both(channel: ChannelId) -> [Self; 2] {
        PlaybackMedia::ALL.map(|media| Self { channel, media })
    }
}

/// Who asks: this session, whose user has this role now.
#[derive(Debug, Clone, Copy)]
pub(super) struct Asker {
    pub(super) who: Participant,
    pub(super) role: Role,
}

/// Request on what a channel plays; the rights are checked by the task, which
/// alone knows the entries and the seats.
#[derive(Debug, Clone)]
pub(super) enum Order {
    /// Acts on an entry (F523).
    Control {
        entry_id: PlaybackEntryId,
        action: PlaybackAction,
    },
    /// Makes an entry that waits play right before another one, or last (F562).
    Move {
        entry_id: PlaybackEntryId,
        before: Option<PlaybackEntryId>,
    },
    /// Removes the entries that wait there (F524).
    Clear(Deck),
    /// Stops everything there (F524).
    Stop(Deck),
    /// The player of the session shows this entry (F534).
    Watch { entry_id: PlaybackEntryId },
    /// It no longer does.
    Unwatch { entry_id: PlaybackEntryId },
    /// It really plays (F534).
    Plays {
        entry_id: PlaybackEntryId,
        played: Played,
    },
    /// It does not play the video (F536).
    Refuses {
        entry_id: PlaybackEntryId,
        finding: Finding,
    },
    /// Asks for the states and the queues.
    Fetch { channel: ChannelId },
}

/// What a player that plays says.
#[derive(Debug, Clone, Copy)]
pub(super) struct Played {
    pub(super) length: PlaybackDuration,
    pub(super) position: PlaybackPosition,
}

/// Entry to add, right already checked.
#[derive(Debug, Clone)]
pub(super) struct NewEntry {
    pub(super) requester: PlaybackRequester,
    /// In a voice channel where the requester must still be.
    pub(super) deck: Deck,
    /// Text channel of its note (F539), told to nobody.
    pub(super) text_channel: ChannelId,
    pub(super) video_id: VideoId,
    pub(super) title: PreviewTitle,
    /// `None`: the viewers will tell.
    pub(super) length: Option<PlaybackDuration>,
}

impl NewEntry {
    /// The entry as it is told, under this identifier.
    pub(super) fn shown(self, entry_id: PlaybackEntryId) -> PlaybackEntry {
        PlaybackEntry {
            entry_id,
            video_id: self.video_id,
            title: self.title,
            requester: self.requester,
            duration_ms: self.length,
        }
    }
}

/// Playlist whose entries are launched.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Playlist {
    pub(super) id: PlaylistId,
    /// Its name, already cleaned; `None`: not known.
    pub(super) title: Option<PreviewTitle>,
}

/// Entries to add together, of the same requester and to the same queue.
#[derive(Debug, Clone)]
pub(super) struct Addition {
    /// At least one, in order; a single one without a playlist.
    pub(super) entries: Vec<NewEntry>,
    /// The playlist they come from: it leaves a note, and they leave none
    /// (F563).
    pub(super) playlist: Option<Playlist>,
}

/// Entry that plays or waits, and what its right depends on (F541).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Launched {
    pub(super) entry_id: PlaybackEntryId,
    pub(super) deck: Deck,
    pub(super) requester: UserId,
}

/// Answer to a request.
pub(super) type Reply = oneshot::Sender<Result<(), ErrorCode>>;

/// What the queue took of the entries to add.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Added {
    /// Place of the first one.
    pub(super) position: QueuePlace,
    pub(super) count: PlaybackCount,
}

/// Answer to an addition.
pub(super) type AddReply = oneshot::Sender<Result<Added, AddRefusal>>;

/// Command passed to the task.
pub(super) enum Command {
    Voice(VoiceEvent),
    Sounded(SoundReport),
    Supplied(Supply),
    Run {
        asker: Asker,
        order: Order,
        reply: Reply,
    },
    Add {
        addition: Addition,
        reply: AddReply,
    },
    /// The note of what was launched with this entry is written.
    Noted {
        launch: PlaybackEntryId,
        message: MessageId,
    },
    Launched {
        reply: oneshot::Sender<Vec<Launched>>,
    },
    Remove {
        entries: HashSet<PlaybackEntryId>,
        reply: Reply,
    },
    Playing {
        reply: oneshot::Sender<Vec<ChannelPlayback>>,
    },
    TellAll {
        user: UserId,
        held: Vec<Deck>,
    },
    Rename {
        user: UserId,
        nickname: Nickname,
    },
}

/// The playback task stopped.
#[derive(Debug, Clone, Copy, thiserror::Error)]
#[error("playback task stopped")]
pub(crate) struct PlaybackClosed;

/// Commands waiting for the task.
pub(crate) struct Inbox(pub(super) mpsc::UnboundedReceiver<Command>);

/// Access to the playback task, cloneable between sessions.
///
/// Unbounded queue: the voice task must never wait for the playback, and each
/// WebSocket session has only one request in progress at a time (bounded by
/// its pace): the queue grows only with the number of sessions.
#[derive(Clone)]
pub(crate) struct PlaybackHandle {
    commands: mpsc::UnboundedSender<Command>,
}

impl PlaybackHandle {
    /// Access to a task that remains to be started with this inbox
    /// ([`super::spawn`]): the voice task needs the former, the latter needs
    /// what comes after it.
    pub(crate) fn channel() -> (Self, Inbox) {
        let (commands, inbox) = mpsc::unbounded_channel();
        (Self { commands }, Inbox(inbox))
    }

    /// Signals a change of seat, without waiting. Sent once the registry was
    /// told of it: the messages that follow are filtered accordingly.
    pub(crate) fn notify(&self, event: VoiceEvent) {
        // Task stopped: the server is stopping.
        let _ = self.commands.send(Command::Voice(event));
    }

    /// Says what happens to the music of a channel, without waiting.
    pub(crate) fn sounded(&self, report: SoundReport) {
        // Task stopped: the server is stopping.
        let _ = self.commands.send(Command::Sounded(report));
    }

    /// Says what the music program gives from now on, without waiting.
    pub(crate) fn supplied(&self, supply: Supply) {
        // Task stopped: the server is stopping.
        let _ = self.commands.send(Command::Supplied(supply));
    }

    /// Everything that plays, music and videos, each with its clock at this
    /// instant, for `welcome` and `view_refreshed`.
    pub(crate) async fn playing(&self) -> Result<Vec<ChannelPlayback>, PlaybackClosed> {
        self.ask(|reply| Command::Playing { reply }).await
    }

    /// Tells `user` what plays in every channel they see, after a state that
    /// may be older than what they already know, or that does not hold it all.
    /// `held`: what plays in this state, and may have stopped since.
    pub(crate) fn tell_all(&self, user: UserId, held: Vec<Deck>) -> Result<(), PlaybackClosed> {
        self.send(Command::TellAll { user, held })
    }

    /// `user` has a new nickname: their entries carry it from now on.
    pub(crate) fn rename(&self, user: UserId, nickname: Nickname) -> Result<(), PlaybackClosed> {
        self.send(Command::Rename { user, nickname })
    }

    /// Runs a request; the answer arrives once what it changed is handed to
    /// the registry.
    pub(super) async fn run(&self, asker: Asker, order: Order) -> Result<(), ErrorCode> {
        self.ask(|reply| Command::Run {
            asker,
            order,
            reply,
        })
        .await
        .map_err(crate::net::internal)?
    }

    /// Adds the first of these entries, as many as the queue takes.
    pub(super) async fn add(
        &self,
        addition: Addition,
    ) -> Result<Result<Added, AddRefusal>, PlaybackClosed> {
        self.ask(|reply| Command::Add { addition, reply }).await
    }

    /// The note of what was launched with the entry `launch` is this message:
    /// those who see the channel learn it with what plays (F539).
    pub(super) fn noted(
        &self,
        launch: PlaybackEntryId,
        message: MessageId,
    ) -> Result<(), PlaybackClosed> {
        self.send(Command::Noted { launch, message })
    }

    /// Every entry that plays or waits.
    pub(super) async fn launched(&self) -> Result<Vec<Launched>, PlaybackClosed> {
        self.ask(|reply| Command::Launched { reply }).await
    }

    /// Removes these entries, wherever they are; one already over is ignored.
    pub(super) async fn remove(&self, entries: HashSet<PlaybackEntryId>) -> Result<(), ErrorCode> {
        self.ask(|reply| Command::Remove { entries, reply })
            .await
            .map_err(crate::net::internal)?
    }

    fn send(&self, command: Command) -> Result<(), PlaybackClosed> {
        self.commands.send(command).map_err(|_| PlaybackClosed)
    }

    async fn ask<T>(
        &self,
        command: impl FnOnce(oneshot::Sender<T>) -> Command,
    ) -> Result<T, PlaybackClosed> {
        let (reply, response) = oneshot::channel();
        self.send(command(reply))?;
        response.await.map_err(|_| PlaybackClosed)
    }
}
