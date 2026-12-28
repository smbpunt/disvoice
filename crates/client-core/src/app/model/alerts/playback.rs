//! Video launched in my voice channel (F554): heard by the others there, only
//! where no video played, whatever the music does. The videos that follow in
//! the queue, the music, and what already played when I came make no sound.

use disvoice_protocol::{ChannelId, CurrentPlayback, PlaybackEvent, PlaybackMedia};

use super::{Alert, Known};
use crate::audio::CueKind;
use crate::servers::ServerId;

/// What a voice channel was last said to play of the videos.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Told {
    /// Nothing was said since I came or since I am connected again: what
    /// comes first is what was already there.
    #[default]
    Unknown,
    /// No video plays.
    Silence,
    /// A video plays, or waits to.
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

/// The videos of my voice channel, as told since I am in it: what is said of
/// the music says nothing of them.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct HeardPlayback {
    room: Option<(ServerId, ChannelId)>,
    video: Told,
}

impl HeardPlayback {
    /// Where I am in voice now: elsewhere, or nowhere, what was told is
    /// forgotten.
    pub(crate) fn follow(&mut self, room: Option<(ServerId, ChannelId)>) {
        if self.room != room {
            *self = Self {
                room,
                ..Self::default()
            };
        }
    }

    /// Connected again to `server`, or no longer in the list: its next words
    /// are the first ones.
    pub(crate) fn forget(&mut self, server: ServerId) {
        if self.room.is_some_and(|(at, _)| at == server) {
            self.video = Told::Unknown;
        }
    }

    /// Takes what this event of `server` says of the videos of my channel; what
    /// was known before it.
    pub(crate) fn hear(&mut self, server: ServerId, event: &PlaybackEvent) -> Told {
        let before = self.video;
        if let PlaybackEvent::PlaybackChanged {
            channel_id,
            media: PlaybackMedia::Video,
            current,
        } = event
            && self.room == Some((server, *channel_id))
        {
            self.video = Told::by(current.as_ref());
        }
        before
    }
}

pub(super) fn alert(event: &PlaybackEvent, known: &Known) -> Alert {
    match event {
        PlaybackEvent::PlaybackChanged {
            channel_id,
            media: PlaybackMedia::Video,
            current: Some(current),
        } if known.played == Told::Silence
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
