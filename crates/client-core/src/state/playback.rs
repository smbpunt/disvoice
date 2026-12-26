//! Music and videos of the voice channels, as the server tells them (F514 to
//! F543): what plays, with the arrival of its clock, the queue and the common
//! volume. The position of the moment is worked out from there
//! (`app::playback`): nothing is counted here.

use std::collections::HashMap;
use std::time::Instant;

use disvoice_protocol::{
    ChannelId, ChannelPlayback, CompanionState, CurrentPlayback, PlaybackClock, PlaybackEntry,
    PlaybackEvent, PlaybackVolume, Role, UserId,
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
    pub(crate) entry: PlaybackEntry,
    pub(crate) clock: HeardClock,
}

impl PlayingNow {
    fn heard(current: &CurrentPlayback, now: Instant) -> Self {
        Self {
            entry: current.entry.clone(),
            clock: HeardClock {
                clock: current.clock,
                heard_at: now,
            },
        }
    }
}

/// What waits in a channel, and its common volume (F526, F543).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ChannelQueue {
    pub(crate) volume: PlaybackVolume,
    /// In order, without what plays.
    pub(crate) entries: Vec<PlaybackEntry>,
}

/// Playbacks of every channel I see, and the queues I am told.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Playbacks {
    playing: HashMap<ChannelId, PlayingNow>,
    queues: HashMap<ChannelId, ChannelQueue>,
    /// The music program, once told to me as an admin (F546).
    companion: Option<CompanionState>,
}

impl Playbacks {
    /// Those of a snapshot; the queues are not in it.
    pub(super) fn announced(playbacks: &[ChannelPlayback], now: Instant) -> Self {
        let playing = playbacks
            .iter()
            .map(|one| (one.channel_id, PlayingNow::heard(&one.current, now)));
        Self {
            playing: playing.collect(),
            queues: HashMap::new(),
            companion: None,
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
    /// What this voice channel plays.
    pub(crate) fn playing(&self, channel: ChannelId) -> Option<&PlayingNow> {
        self.playbacks.playing.get(&channel)
    }

    /// What waits there and its volume: known for my voice channel, and for
    /// all of them to an admin (F543).
    pub(crate) fn playback_queue(&self, channel: ChannelId) -> Option<&ChannelQueue> {
        self.playbacks.queues.get(&channel)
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
                current,
            } => {
                let playing = &mut self.playbacks.playing;
                match current {
                    Some(current) => {
                        playing.insert(*channel_id, PlayingNow::heard(current, now));
                    }
                    None => {
                        playing.remove(channel_id);
                    }
                }
            }
            PlaybackEvent::PlaybackQueueChanged {
                channel_id,
                volume,
                entries,
            } => {
                let queue = ChannelQueue {
                    volume: *volume,
                    entries: entries.as_slice().to_vec(),
                };
                self.playbacks.queues.insert(*channel_id, queue);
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
        self.playbacks.playing.retain(|id, _| known(id));
        self.playbacks.queues.retain(|id, _| known(id));
    }

    /// `user` changed channel or role: if it is me, the queues and the music
    /// program no longer told to me would grow old (F543, F546).
    pub(super) fn follow_queues_told(&mut self, user: UserId) {
        if user == self.me && self.role != Role::Admin {
            self.playbacks.companion = None;
            let mine = self.active_voice_channel();
            let queues = &mut self.playbacks.queues;
            queues.retain(|channel, _| Some(*channel) == mine);
        }
    }
}
