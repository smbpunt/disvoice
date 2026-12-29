//! What I may do to the playback of a voice channel (F516, F522, F524), to
//! offer only what is possible and to say why the rest is not. The music and
//! the video are apart: each question is about one of them (F521). The server
//! checks each request and remains the judge.

use disvoice_protocol::{
    ChannelAudience, ChannelId, ChannelKind, FeatureState, PlaybackEntry, PlaybackMedia,
    PlaybackPolicy, PlaybackState, Role, UserId,
};

use super::{Control, control};
use crate::app::composer::command::CommandWord;
use crate::state::ServerState;
use crate::state::playback::PlayingNow;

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
    /// Nothing plays: nothing at all, or not the one that was named.
    NothingPlays(Option<PlaybackMedia>),
    /// Music and a video play: this command does not say which one (F514).
    WhichOne(CommandWord),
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
    state: &'a ServerState,
    channel: ChannelId,
    present: Vec<UserId>,
    policy: PlaybackPolicy,
}

impl<'a> ChannelFacts<'a> {
    pub(crate) fn of(state: &'a ServerState, channel: ChannelId) -> Self {
        let info = state.channel(channel);
        Self {
            state,
            channel,
            present: state.voice_participants(channel),
            policy: info.map_or(PlaybackPolicy::Nobody, |info| match info.kind {
                // A guest of a reserved channel launches nothing there.
                ChannelKind::Voice { .. }
                    if info.audience == ChannelAudience::Admins && state.role() != Role::Admin =>
                {
                    PlaybackPolicy::Nobody
                }
                ChannelKind::Voice { playback, .. } => playback,
                ChannelKind::Text => PlaybackPolicy::Nobody,
            }),
        }
    }

    /// The music, or the video, launched and not over: paused, or watched by
    /// nobody, it still counts (F514).
    fn playing(&self, media: PlaybackMedia) -> Result<&'a PlayingNow, PlaybackRefusal> {
        let playing = self.state.playing(self.channel, media);
        playing.ok_or(PlaybackRefusal::NothingPlays(Some(media)))
    }

    /// What waits in this queue, in order.
    pub(crate) fn queue(&self, media: PlaybackMedia) -> &'a [PlaybackEntry] {
        let queue = self.state.playback_queue(self.channel, media);
        queue.unwrap_or_default()
    }

    /// Do I control this item (F522)?
    pub(crate) fn controls(&self, entry: &PlaybackEntry) -> bool {
        let me = (self.state.user_id(), self.state.role());
        control(me, entry.requester.user_id, &self.present) == Control::Mine
    }

    /// The item that plays, if I control it.
    pub(crate) fn controlled(
        &self,
        media: PlaybackMedia,
    ) -> Result<&'a PlayingNow, PlaybackRefusal> {
        let playing = self.playing(media)?;
        if self.controls(&playing.entry) {
            Ok(playing)
        } else {
            Err(PlaybackRefusal::NoControl)
        }
    }

    /// Is the music program there? Without it, neither music, nor a title,
    /// nor a playlist (F546).
    pub(crate) fn music_program(&self) -> Result<(), PlaybackRefusal> {
        match self.state.features().music {
            FeatureState::Enabled => Ok(()),
            FeatureState::Disabled => Err(PlaybackRefusal::Unavailable),
        }
    }

    fn enabled(&self) -> Result<(), PlaybackRefusal> {
        match self.state.features().playback {
            FeatureState::Enabled => Ok(()),
            FeatureState::Disabled => Err(PlaybackRefusal::Disabled),
        }
    }

    /// May I launch music, or a video, here now (F541, F546)?
    pub(crate) fn may_launch(&self, media: PlaybackMedia) -> Result<(), PlaybackRefusal> {
        self.enabled()?;
        match (self.policy, self.state.role()) {
            (PlaybackPolicy::Everyone, _) | (PlaybackPolicy::Admins, Role::Admin) => {}
            (PlaybackPolicy::Admins, Role::Member) | (PlaybackPolicy::Nobody, _) => {
                return Err(PlaybackRefusal::NotAllowed);
            }
        }
        match media {
            PlaybackMedia::Music => self.music_program(),
            PlaybackMedia::Video => Ok(()),
        }
    }

    /// The music or the video that this command acts on, if I may (F514):
    /// `named`, or the only one that plays.
    pub(crate) fn aim(
        &self,
        word: CommandWord,
        named: Option<PlaybackMedia>,
    ) -> Result<PlaybackMedia, PlaybackRefusal> {
        self.enabled()?;
        if word == CommandWord::Stop {
            self.admin()?;
        }
        let media = match named {
            Some(media) => media,
            None => self.the_one(word)?,
        };
        self.may(word, media).map(|()| media)
    }

    /// The one that plays, when the command names none.
    fn the_one(&self, word: CommandWord) -> Result<PlaybackMedia, PlaybackRefusal> {
        let plays = |media| self.playing(media).is_ok();
        match (plays(PlaybackMedia::Music), plays(PlaybackMedia::Video)) {
            // Only a video has a speed.
            (true, true) if word == CommandWord::Speed => Ok(PlaybackMedia::Video),
            (true, true) => Err(PlaybackRefusal::WhichOne(word)),
            (true, false) => Ok(PlaybackMedia::Music),
            (false, true) => Ok(PlaybackMedia::Video),
            (false, false) => Err(PlaybackRefusal::NothingPlays(None)),
        }
    }

    /// Is this command possible for me now on this one, whatever is written
    /// after it?
    fn may(&self, word: CommandWord, media: PlaybackMedia) -> Result<(), PlaybackRefusal> {
        match word {
            CommandWord::Play => self.may_launch(PlaybackMedia::Music),
            CommandWord::Watch => self.may_launch(PlaybackMedia::Video),
            CommandWord::Pause | CommandWord::Resume | CommandWord::Seek | CommandWord::Skip => {
                self.controlled(media).map(|_| ())
            }
            CommandWord::Speed => match media {
                PlaybackMedia::Video => self.controlled(media).map(|_| ()),
                PlaybackMedia::Music => {
                    self.playing(media)?;
                    Err(PlaybackRefusal::MusicSpeed)
                }
            },
            CommandWord::Queue => self.playing(media).map(|_| ()),
            CommandWord::Remove => self.may_remove(media),
            CommandWord::Clear => self.may_clear(media),
            CommandWord::Stop => self.may_stop(media),
        }
    }

    /// The commands offered after `!` (F529): possible, and of some use now, on
    /// the music or on the video.
    pub(crate) fn offered(&self) -> Vec<CommandWord> {
        if self.enabled().is_err() {
            return Vec::new();
        }
        let possible = |word: &CommandWord| {
            let mut any = PlaybackMedia::ALL.into_iter();
            any.any(|media| self.useful(*word, media) && self.may(*word, media).is_ok())
        };
        CommandWord::ALL.into_iter().filter(possible).collect()
    }

    /// Neither a pause of what is paused, nor the reverse.
    fn useful(&self, word: CommandWord, media: PlaybackMedia) -> bool {
        let playing = self.playing(media);
        let paused =
            playing.is_ok_and(|playing| playing.clock.clock.state == PlaybackState::Paused);
        match word {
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
        }
    }

    /// All of it, what plays and its queue (F524)?
    pub(crate) fn may_stop(&self, media: PlaybackMedia) -> Result<(), PlaybackRefusal> {
        self.admin().and_then(|()| self.playing(media).map(|_| ()))
    }

    /// Admins alone stop it, empty it or change its order (F524, F562).
    pub(crate) fn admin(&self) -> Result<(), PlaybackRefusal> {
        match self.state.role() {
            Role::Admin => Ok(()),
            Role::Member => Err(PlaybackRefusal::AdminOnly),
        }
    }

    fn may_remove(&self, media: PlaybackMedia) -> Result<(), PlaybackRefusal> {
        self.playing(media)?;
        let queue = self.queue(media);
        if queue.is_empty() {
            Err(PlaybackRefusal::NothingToClear)
        } else if queue.iter().any(|entry| self.controls(entry)) {
            Ok(())
        } else {
            Err(PlaybackRefusal::NoControl)
        }
    }

    /// Would "clear" remove something, of all for an admin, of mine otherwise?
    pub(crate) fn may_clear(&self, media: PlaybackMedia) -> Result<(), PlaybackRefusal> {
        self.playing(media)?;
        let me = self.state.user_id();
        let goes = |entry: &PlaybackEntry| match self.state.role() {
            Role::Admin => true,
            Role::Member => entry.requester.user_id == me,
        };
        let clears = self.queue(media).iter().any(goes);
        clears.then_some(()).ok_or(PlaybackRefusal::NothingToClear)
    }
}
