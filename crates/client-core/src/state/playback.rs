//! Music and videos of the voice channels, as the server tells them (F514 to
//! F543): what plays, with the arrival of its clock, and the queues, for the
//! music and for the videos apart. The position of the moment is worked out from
//! there (`app::playback`): nothing is counted here.

use std::collections::HashMap;
use std::time::Instant;

use disvoice_protocol::{
    ChannelId, ChannelPlayback, CompanionState, CurrentPlayback, PlaybackClock, PlaybackEntry,
    PlaybackEvent, PlaybackMedia, PlaybackQueue, PlaybackQueueChange, Role, UserId,
};

use super::ServerState;

/// Shared clock of an item, and when it arrived: the position it carries is
/// the one of its sending (F534). No time of the wall is compared.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct HeardClock {
    pub(crate) clock: PlaybackClock,
    pub(crate) heard_at: Instant,
}

/// What a voice channel plays.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PlayingNow {
    pub(crate) media: PlaybackMedia,
    pub(crate) entry: PlaybackEntry,
    pub(crate) clock: HeardClock,
}

impl PlayingNow {
    fn heard(media: PlaybackMedia, current: &CurrentPlayback, now: Instant) -> Self {
        Self {
            media,
            entry: current.entry.clone(),
            clock: HeardClock {
                clock: current.clock,
                heard_at: now,
            },
        }
    }
}

/// An item that waits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Waiting<'a> {
    pub(crate) media: PlaybackMedia,
    pub(crate) entry: &'a PlaybackEntry,
}

/// The music of a channel, or its videos: one says nothing of the other.
type Queue = (ChannelId, PlaybackMedia);

/// Playbacks of every channel I see, and the queues I am told.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Playbacks {
    playing: HashMap<Queue, PlayingNow>,
    /// Kind last said to play in each channel: the one that is shown.
    shown: HashMap<ChannelId, PlaybackMedia>,
    /// In order, without what plays.
    queues: HashMap<Queue, PlaybackQueue>,
    /// The music program, once told to me as an admin (F546).
    companion: Option<CompanionState>,
}

impl Playbacks {
    /// Those of a snapshot; the queues are not in it.
    pub(super) fn announced(playbacks: &[ChannelPlayback], now: Instant) -> Self {
        let mut announced = Self::default();
        for one in playbacks {
            announced.changed((one.channel_id, one.media), Some(&one.current), now);
        }
        announced
    }

    /// `current`: what plays there now, `None` for nothing.
    fn changed(&mut self, queue: Queue, current: Option<&CurrentPlayback>, now: Instant) {
        let (channel, media) = queue;
        match current {
            Some(current) => {
                let playing = PlayingNow::heard(media, current, now);
                self.playing.insert(queue, playing);
                self.shown.insert(channel, media);
            }
            None => {
                self.playing.remove(&queue);
            }
        }
    }

    /// A queue never told is unknown: a difference with it says nothing.
    fn queue_changed(&mut self, queue: Queue, change: &PlaybackQueueChange) {
        let known = match change {
            PlaybackQueueChange::Replaced { .. } => Some(PlaybackQueue::default()),
            PlaybackQueueChange::Added { .. }
            | PlaybackQueueChange::Removed { .. }
            | PlaybackQueueChange::Moved { .. } => self.queues.remove(&queue),
        };
        if let Some(known) = known {
            self.queues.insert(queue, known.changed(change.clone()));
        }
    }

    /// Takes the queues and the music program of `before`: a refreshed view
    /// does not send them again.
    pub(super) fn keep_told(&mut self, before: Self) {
        self.queues = before.queues;
        self.companion = before.companion;
    }
}

impl ServerState {
    /// What this voice channel plays: the last it was said to, if music and a
    /// video play at once.
    pub(crate) fn playing(&self, channel: ChannelId) -> Option<&PlayingNow> {
        let shown = *self.playbacks.shown.get(&channel)?;
        let playing = |media| self.playbacks.playing.get(&(channel, media));
        playing(shown).or_else(|| PlaybackMedia::ALL.into_iter().find_map(playing))
    }

    /// What waits there, music and videos together in the order they were
    /// launched: known for my voice channel, and for all of them to an admin
    /// (F543). One of the two alone is not what waits there.
    pub(crate) fn playback_queue(&self, channel: ChannelId) -> Option<Vec<Waiting<'_>>> {
        let queue = |media| {
            let queue = self.playbacks.queues.get(&(channel, media))?;
            let entries = queue.as_slice().iter();
            Some(
                entries
                    .map(move |entry| Waiting { media, entry })
                    .peekable(),
            )
        };
        let mut queues = [queue(PlaybackMedia::Music)?, queue(PlaybackMedia::Video)?];
        let mut merged = Vec::new();
        // Each queue keeps its order; the numbers say who came first.
        while let Some(next) = queues
            .iter_mut()
            .filter_map(|queue| Some((queue.peek()?.entry.entry_id, queue)))
            .min_by_key(|(first, _)| *first)
            .and_then(|(_, queue)| queue.next())
        {
            merged.push(next);
        }
        Some(merged)
    }

    /// State of the music program, for an admin who asked for it (F546).
    pub(crate) fn music_program(&self) -> Option<&CompanionState> {
        self.playbacks.companion.as_ref()
    }

    /// What plays, the queues and the music program; the answers to a
    /// request and the notices are for the screen alone.
    pub(super) fn playback_event(&mut self, event: &PlaybackEvent, now: Instant) {
        match event {
            PlaybackEvent::PlaybackChanged {
                channel_id,
                media,
                current,
            } => {
                let queue = (*channel_id, *media);
                self.playbacks.changed(queue, current.as_ref(), now);
            }
            PlaybackEvent::PlaybackQueueChanged {
                channel_id,
                media,
                change,
            } => {
                let queue = (*channel_id, *media);
                self.playbacks.queue_changed(queue, change);
            }
            PlaybackEvent::PlaybackStatus { companion, .. } => {
                self.playbacks.companion = Some(companion.clone());
            }
            PlaybackEvent::PlaybackStopped { .. }
            | PlaybackEvent::PlaybackQueued { .. }
            | PlaybackEvent::PlaybackFailed { .. }
            | PlaybackEvent::PlaybackSearchResults { .. } => {}
        }
    }

    /// A channel I no longer see says nothing more of what it plays.
    pub(super) fn forget_playbacks_of_gone_channels(&mut self) {
        let known = |id: &ChannelId| self.channels.iter().any(|channel| channel.id == *id);
        self.playbacks.playing.retain(|(id, _), _| known(id));
        self.playbacks.shown.retain(|id, _| known(id));
        self.playbacks.queues.retain(|(id, _), _| known(id));
    }

    /// `user` changed channel or role: if it is me, the queues and the music
    /// program no longer told to me would grow old (F543, F546).
    pub(super) fn follow_queues_told(&mut self, user: UserId) {
        if user == self.me && self.role != Role::Admin {
            self.playbacks.companion = None;
            let mine = self.active_voice_channel();
            let queues = &mut self.playbacks.queues;
            queues.retain(|(channel, _), _| Some(*channel) == mine);
        }
    }
}
