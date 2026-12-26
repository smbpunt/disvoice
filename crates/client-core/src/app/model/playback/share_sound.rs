//! The sound of the player and my own share. The sound of a shared screen is
//! that of the whole computer, less Disvoice; the player sounds in processes
//! that are not Disvoice's, and no system leaves both out. So the viewers of my
//! screen hear silence while I watch: they have their own player, and would
//! hear the video twice. A shared window sends its own sound alone.

use std::time::{Duration, Instant};

use disvoice_protocol::ShareSource;

use super::super::super::command::{Command, ShareCommand};
use super::super::{AppModel, SentSound};
use super::left;
use crate::media::SharedSound;

/// Time left to a player just paused or closed to be silent, its last sounds
/// out of the capture.
const TAIL: Duration = Duration::from_secs(2);

/// What the engine was told of the sound of my share, and why.
#[derive(Debug, Clone, Default)]
pub(super) struct ShareSilence {
    told: SharedSound,
    player: Sounding,
}

/// Can the player be heard?
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Sounding {
    #[default]
    Never,
    Now,
    /// No longer, since then.
    Until(Instant),
}

impl AppModel {
    /// The viewers of my share hear it, or silence: to do before the player is
    /// told anything.
    pub(super) fn follow_share_sound(&mut self) -> Option<Command> {
        let now = self.storage.clock.now();
        let player = match (self.player_sounds(), self.playback.silence.player) {
            (true, _) => Sounding::Now,
            (false, Sounding::Now) => Sounding::Until(now),
            (false, before) => before,
        };
        let sounds = match player {
            Sounding::Never => false,
            Sounding::Now => true,
            Sounding::Until(since) => left(since, TAIL, now) > Duration::ZERO,
        };
        let sound = if sounds && self.shares_all_sounds() {
            SharedSound::Silence
        } else {
            SharedSound::Captured
        };
        let silence = &mut self.playback.silence;
        silence.player = player;
        let changed = std::mem::replace(&mut silence.told, sound) != sound;
        changed.then_some(Command::Share(ShareCommand::Sound(sound)))
    }

    /// Time left before the viewers hear my share again.
    pub(super) fn share_sound_back_in(&self, now: Instant) -> Option<Duration> {
        let silence = &self.playback.silence;
        match (silence.told, silence.player) {
            (SharedSound::Captured, _) | (SharedSound::Silence, Sounding::Never) => None,
            // Closed since: that is still to be noted.
            (SharedSound::Silence, Sounding::Now) => {
                (!self.player_sounds()).then_some(Duration::ZERO)
            }
            (SharedSound::Silence, Sounding::Until(since)) => Some(left(since, TAIL, now)),
        }
    }

    /// Is my share silent because I watch a video?
    pub(crate) fn share_silenced(&self) -> bool {
        self.playback.silence.told == SharedSound::Silence
    }

    fn player_sounds(&self) -> bool {
        let watch = self.playback.watch.as_ref();
        let open = watch.and_then(|watch| watch.player.as_ref());
        open.is_some_and(|open| open.hidden.is_none())
    }

    /// Does a share of mine carry the sound of the computer, or is it about to?
    fn shares_all_sounds(&self) -> bool {
        self.share
            .outgoing
            .sources()
            .any(|shared| shared.source == ShareSource::Screen && shared.sound == SentSound::Sent)
    }
}
