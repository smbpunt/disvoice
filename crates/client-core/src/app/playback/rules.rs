//! What I may do to the playback of a voice channel (F516, F522, F524), to
//! offer only what is possible and to say why the rest is not. The server
//! checks each request and remains the judge.

use disvoice_protocol::{
    ChannelAudience, ChannelId, ChannelKind, FeatureState, PlaybackEntry, PlaybackMedia,
    PlaybackPolicy, PlaybackState, Role, UserId,
};

use super::{Control, control};
use crate::app::composer::command::CommandWord;
use crate::state::ServerState;
use crate::state::playback::{PlayingNow, Waiting};

/// Why nothing is sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PlaybackRefusal {
    /// Written in a direct message or a group.
    InConversation,
    /// The connection to the server is lost.
    Offline,
    /// I am in no voice channel of this server.
    NotInVoice,
    /// Switched off for the whole server (F542).
    Disabled,
    /// The right to launch of the channel does not name me (F541).
    NotAllowed,
    /// Needs the music program, which the server does not have (F546).
    Unavailable,
    /// Nothing plays.
    NothingPlays,
    /// I do not control the item (F522).
    NoControl,
    /// Admins only (F524).
    AdminOnly,
    /// Nothing waits that I may remove.
    NothingToClear,
    /// No item has this number in the queue.
    NoSuchNumber(usize),
    /// Music has one speed (F523).
    MusicSpeed,
}

/// What the answer depends on, for one voice channel.
pub(crate) struct ChannelFacts<'a> {
    me: (UserId, Role),
    present: Vec<UserId>,
    feature: FeatureState,
    music: FeatureState,
    policy: PlaybackPolicy,
    pub(crate) playing: Option<&'a PlayingNow>,
    /// What waits, in order.
    pub(crate) queue: Vec<Waiting<'a>>,
}

impl<'a> ChannelFacts<'a> {
    pub(crate) fn of(state: &'a ServerState, channel: ChannelId) -> Self {
        let me = (state.user_id(), state.role());
        let info = state.channel(channel);
        Self {
            me,
            present: state.voice_participants(channel),
            feature: state.features().playback,
            music: state.features().music,
            policy: info.map_or(PlaybackPolicy::Nobody, |info| match info.kind {
                // A guest of a reserved channel launches nothing there.
                ChannelKind::Voice { .. }
                    if info.audience == ChannelAudience::Admins && me.1 != Role::Admin =>
                {
                    PlaybackPolicy::Nobody
                }
                ChannelKind::Voice { playback, .. } => playback,
                ChannelKind::Text => PlaybackPolicy::Nobody,
            }),
            playing: state.playing(channel),
            queue: state.playback_queue(channel).unwrap_or_default(),
        }
    }

    /// Do I control this item (F522)?
    pub(crate) fn controls(&self, entry: &PlaybackEntry) -> bool {
        control(self.me, entry.requester.user_id, &self.present) == Control::Mine
    }

    /// The item that plays, if I control it.
    pub(crate) fn controlled(&self) -> Result<&'a PlayingNow, PlaybackRefusal> {
        let playing = self.playing.ok_or(PlaybackRefusal::NothingPlays)?;
        if self.controls(&playing.entry) {
            Ok(playing)
        } else {
            Err(PlaybackRefusal::NoControl)
        }
    }

    /// Music or video: the kind that plays, on which `!stop` and `!clear` act.
    pub(crate) fn media(&self) -> Result<PlaybackMedia, PlaybackRefusal> {
        let playing = self.playing.ok_or(PlaybackRefusal::NothingPlays)?;
        Ok(playing.media)
    }

    /// Is the music program there? Without it, neither music, nor a title,
    /// nor a playlist (F546).
    pub(crate) fn music(&self) -> Result<(), PlaybackRefusal> {
        match self.music {
            FeatureState::Enabled => Ok(()),
            FeatureState::Disabled => Err(PlaybackRefusal::Unavailable),
        }
    }

    /// Is this command possible for me now, whatever is written after it?
    pub(crate) fn check(&self, word: CommandWord) -> Result<(), PlaybackRefusal> {
        match self.feature {
            FeatureState::Enabled => {}
            FeatureState::Disabled => return Err(PlaybackRefusal::Disabled),
        }
        match word {
            CommandWord::Watch => self.may_launch(),
            CommandWord::Play => self.may_launch().and_then(|()| self.music()),
            CommandWord::Pause | CommandWord::Resume | CommandWord::Seek | CommandWord::Skip => {
                self.controlled().map(|_| ())
            }
            CommandWord::Speed => match self.controlled()?.media {
                PlaybackMedia::Video => Ok(()),
                PlaybackMedia::Music => Err(PlaybackRefusal::MusicSpeed),
            },
            CommandWord::Queue => Ok(()),
            CommandWord::Remove => self.may_remove(),
            CommandWord::Clear => self.may_clear(),
            CommandWord::Stop => match (self.me.1, self.playing) {
                (Role::Member, _) => Err(PlaybackRefusal::AdminOnly),
                (Role::Admin, None) => Err(PlaybackRefusal::NothingPlays),
                (Role::Admin, Some(_)) => Ok(()),
            },
        }
    }

    /// The commands offered after `!` (F529): possible, and of some use now.
    pub(crate) fn offered(&self) -> Vec<CommandWord> {
        let paused = self
            .playing
            .is_some_and(|playing| playing.clock.clock.state == PlaybackState::Paused);
        let useful = |word: &CommandWord| match word {
            CommandWord::Pause => !paused,
            CommandWord::Resume => paused,
            CommandWord::Play
            | CommandWord::Watch
            | CommandWord::Seek
            | CommandWord::Skip
            | CommandWord::Remove
            | CommandWord::Speed
            | CommandWord::Queue
            | CommandWord::Stop
            | CommandWord::Clear => true,
        };
        let words = CommandWord::ALL.into_iter();
        words
            .filter(|word| useful(word) && self.check(*word).is_ok())
            .collect()
    }

    fn may_launch(&self) -> Result<(), PlaybackRefusal> {
        match (self.policy, self.me.1) {
            (PlaybackPolicy::Everyone, _) | (PlaybackPolicy::Admins, Role::Admin) => Ok(()),
            (PlaybackPolicy::Admins, Role::Member) | (PlaybackPolicy::Nobody, _) => {
                Err(PlaybackRefusal::NotAllowed)
            }
        }
    }

    fn may_remove(&self) -> Result<(), PlaybackRefusal> {
        if self.queue.is_empty() {
            Err(PlaybackRefusal::NothingToClear)
        } else if self
            .queue
            .iter()
            .any(|waiting| self.controls(waiting.entry))
        {
            Ok(())
        } else {
            Err(PlaybackRefusal::NoControl)
        }
    }

    fn may_clear(&self) -> Result<(), PlaybackRefusal> {
        let (me, role) = self.me;
        let media = self.media()?;
        let goes = |waiting: &Waiting<'_>| {
            waiting.media == media
                && match role {
                    Role::Admin => true,
                    Role::Member => waiting.entry.requester.user_id == me,
                }
        };
        let clears = self.queue.iter().any(goes);
        clears.then_some(()).ok_or(PlaybackRefusal::NothingToClear)
    }
}
