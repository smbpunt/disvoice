//! Music and videos of the voice channels, as the server tells them (F514 to
//! F543): what plays, with the arrival of its clock, and the queues, for the
//! music and for the videos apart. The position of the moment is worked out from
//! there (`app::playback`): nothing is counted here.

use std::collections::HashMap;
use std::time::Instant;

use disvoice_protocol::{
    ChannelId, ChannelPlayback, CompanionState, CurrentPlayback, MessageId, PlaybackClock,
    PlaybackEntry, PlaybackEvent, PlaybackHold, PlaybackMedia, PlaybackQueue, PlaybackQueueChange,
    UserId,
};

use super::ServerState;
use super::nicknames::Renamed;
use crate::state::rights::ServerRight;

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
    /// Message of the chat that says it was launched, that of its playlist if
    /// it comes from one (F539, F563).
    pub(crate) note: Option<MessageId>,
    /// What holds this music back, as told with the clock (F549, F564).
    pub(crate) hold: Option<PlaybackHold>,
}

impl PlayingNow {
    /// Nothing can play this music again for now, nor move it: only the next
    /// one can be asked for.
    pub(crate) fn is_stuck(&self) -> bool {
        match self.hold {
            Some(PlaybackHold::Refused { .. } | PlaybackHold::Lost) => true,
            Some(PlaybackHold::Ready | PlaybackHold::Unknown) | None => false,
        }
    }

    fn heard(media: PlaybackMedia, current: &CurrentPlayback, now: Instant) -> Self {
        Self {
            media,
            entry: current.entry.clone(),
            clock: HeardClock {
                clock: current.clock,
                heard_at: now,
            },
            note: current.note,
            hold: current.hold,
        }
    }
}

/// The music of a channel, or its videos: one says nothing of the other.
type Queue = (ChannelId, PlaybackMedia);

/// Playbacks of every channel I see, and the queues I am told.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Playbacks {
    playing: HashMap<Queue, PlayingNow>,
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
        match current {
            Some(current) => {
                let playing = PlayingNow::heard(queue.1, current, now);
                self.playing.insert(queue, playing);
            }
            None => {
                self.playing.remove(&queue);
            }
        }
    }

    /// A queue never told is unknown: a difference with it says nothing.
    fn queue_changed(&mut self, queue: Queue, change: &PlaybackQueueChange) {
        let known = PlaybackQueue::followed(self.queues.remove(&queue), change.clone());
        if let Some(known) = known {
            self.queues.insert(queue, known);
        }
    }

    /// Whoever asked for these entries was renamed since the server sent them:
    /// it does not send them again (F280).
    fn follow(&mut self, renamed: &Renamed) {
        for playing in self.playing.values_mut() {
            renamed.follow_entry(&mut playing.entry);
        }
        let of_former_names = |queue: &&mut PlaybackQueue| {
            let mut entries = queue.as_slice().iter();
            entries.any(|entry| renamed.is_former(entry))
        };
        for queue in self.queues.values_mut().filter(of_former_names) {
            let mut entries = std::mem::take(queue).into_inner();
            let all = entries.iter_mut();
            all.for_each(|entry| renamed.follow_entry(entry));
            *queue = PlaybackQueue::new(entries).expect("the same entries in the same order");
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
    /// The music, or the video, that this voice channel plays: one says nothing
    /// of the other (F521).
    pub(crate) fn playing(&self, channel: ChannelId, media: PlaybackMedia) -> Option<&PlayingNow> {
        self.playbacks.playing.get(&(channel, media))
    }

    /// All that this voice channel plays: the music, then the video.
    pub(crate) fn all_playing(&self, channel: ChannelId) -> impl Iterator<Item = &PlayingNow> {
        PlaybackMedia::ALL
            .into_iter()
            .filter_map(move |media| self.playing(channel, media))
    }

    /// The voice channel whose current video this message is the note of (F539),
    /// if I see that channel. Music has nothing to be seen.
    pub(crate) fn video_of_note(&self, note: MessageId) -> Option<ChannelId> {
        let mut playing = self.playbacks.playing.iter();
        playing.find_map(|((channel, media), playing)| match media {
            PlaybackMedia::Video => (playing.note == Some(note)).then_some(*channel),
            PlaybackMedia::Music => None,
        })
    }

    /// What waits there in this queue, in order: known for my voice channel,
    /// and for all of them to an admin (F543).
    pub(crate) fn playback_queue(
        &self,
        channel: ChannelId,
        media: PlaybackMedia,
    ) -> Option<&[PlaybackEntry]> {
        let queue = self.playbacks.queues.get(&(channel, media))?;
        Some(queue.as_slice())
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
        self.follow_requesters();
    }

    /// The entries show the latest nickname of whoever asked for them.
    pub(super) fn follow_requesters(&mut self) {
        self.playbacks.follow(&self.renamed);
    }

    /// A channel I no longer see says nothing more of what it plays.
    pub(super) fn forget_playbacks_of_gone_channels(&mut self) {
        let known = |id: &ChannelId| self.channels.iter().any(|channel| channel.id == *id);
        self.playbacks.playing.retain(|(id, _), _| known(id));
        self.playbacks.queues.retain(|(id, _), _| known(id));
    }

    /// `user` changed channel or role: if it is me, the queues and the music
    /// program no longer told to me would grow old (F543, F546).
    pub(super) fn follow_queues_told(&mut self, user: UserId) {
        if user != self.me {
            return;
        }
        if !self.may(ServerRight::Administer) {
            self.playbacks.companion = None;
        }
        if !self.may(ServerRight::ModerateVoice) {
            let mine = self.active_voice_channel();
            let queues = &mut self.playbacks.queues;
            queues.retain(|(channel, _), _| Some(*channel) == mine);
        }
    }
}
