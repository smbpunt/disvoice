//! Video launched in my voice channel (F554): heard by the others there, only
//! where nothing played. The videos that follow in the queue, the music, and
//! what already played when I came make no sound.

use disvoice_protocol::{ChannelId, CurrentPlayback, PlaybackEvent, PlaybackMedia};

use super::{Alert, Known};
use crate::audio::CueKind;
use crate::servers::ServerId;

/// What a voice channel was last said to play.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Told {
    /// Nothing was said since I came or since I am connected again: what
    /// comes first is what was already there.
    #[default]
    Unknown,
    /// Nothing plays.
    Silence,
    /// Something plays, or waits to.
    Playing,
}

impl Told {
    fn by(current: Option<&CurrentPlayback>) -> Self {
        match current {
            Some(_) => Self::Playing,
            None => Self::Silence,
        }
    }
}

/// What my voice channel was last said to play, since I am in it.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct HeardPlayback {
    room: Option<(ServerId, ChannelId)>,
    told: Told,
}

impl HeardPlayback {
    /// Where I am in voice now: elsewhere, or nowhere, what was told is
    /// forgotten.
    pub(crate) fn follow(&mut self, room: Option<(ServerId, ChannelId)>) {
        if self.room != room {
            *self = Self {
                room,
                told: Told::Unknown,
            };
        }
    }

    /// Connected again to `server`, or no longer in the list: its next words
    /// are the first ones.
    pub(crate) fn forget(&mut self, server: ServerId) {
        if self.room.is_some_and(|(at, _)| at == server) {
            self.told = Told::Unknown;
        }
    }

    /// Takes what this event of `server` says of my channel; what was known
    /// before it.
    pub(crate) fn hear(&mut self, server: ServerId, event: &PlaybackEvent) -> Told {
        let before = self.told;
        if let PlaybackEvent::PlaybackChanged {
            channel_id,
            current,
        } = event
            && self.room == Some((server, *channel_id))
        {
            self.told = Told::by(current.as_ref());
        }
        before
    }
}

pub(super) fn alert(event: &PlaybackEvent, known: &Known) -> Alert {
    match event {
        PlaybackEvent::PlaybackChanged {
            channel_id,
            current: Some(current),
        } if known.played == Told::Silence
            && current.entry.media == PlaybackMedia::Video
            && known.witnessed(current.entry.requester.user_id, Some(*channel_id)) =>
        {
            Alert::cue(CueKind::VideoLaunched)
        }
        PlaybackEvent::PlaybackChanged { .. }
        | PlaybackEvent::PlaybackQueueChanged { .. }
        | PlaybackEvent::PlaybackStopped { .. }
        | PlaybackEvent::PlaybackQueued { .. }
        | PlaybackEvent::PlaybackFailed { .. }
        | PlaybackEvent::PlaybackSearchResults { .. }
        | PlaybackEvent::PlaybackStatus { .. } => Alert::default(),
    }
}
