//! The sound chosen in the player (F526): given to the next one, its volume
//! kept from one launch to the next. The rule is [`ViewerSound`].

use std::time::{Duration, Instant};

use super::super::super::command::Command;
use super::super::super::playback::{OnAir, ViewerSound};
use super::super::AppModel;
use super::{PlaybackModel, Player, left, player};
use crate::audio::MuteState;
use crate::player::{PlayerCommand, PlayerOrder, PlayerSound};

/// The volume is saved this long after the last gesture: a slider dragged
/// writes the file once.
const SAVED_AFTER: Duration = Duration::from_secs(1);

impl Player {
    /// Before it is ready, the page would lose the order: it is given then.
    pub(super) fn follow_headset(&mut self, now: Instant, headset: MuteState) -> Option<Command> {
        if !self.viewer.is_ready() {
            return None;
        }
        let order = self.sound.follow(now, headset)?;
        Some(self.ordered(order))
    }

    fn ordered(&self, order: PlayerOrder) -> Command {
        player(PlayerCommand::Order(self.id, order))
    }
}

impl PlaybackModel {
    /// Time left before the volume chosen is saved.
    pub(super) fn volume_saved_in(&self, now: Instant) -> Option<Duration> {
        self.unsaved.map(|since| left(since, SAVED_AFTER, now))
    }
}

impl AppModel {
    /// The sound of a player that opens now: the volume kept, muted if the one
    /// before was, or by my headset.
    pub(super) fn new_sound(&self) -> ViewerSound {
        let chosen = PlayerSound {
            volume: self.prefs.player_volume.into(),
            mute: self.playback.mute,
        };
        ViewerSound::new(chosen, self.prefs.audio.mute, self.storage.clock.now())
    }

    /// The player says how it sounds: what the person chose there is kept.
    pub(super) fn sound_seen(&mut self, seen: Option<PlayerSound>) -> Option<Command> {
        let now = self.storage.clock.now();
        let watch = self.playback.watch.as_mut();
        let open = watch.and_then(|watch| watch.player.as_mut())?;
        let on_air = if open.viewer.shows_another() {
            OnAir::Another
        } else {
            OnAir::Video
        };
        let order = open.sound.seen(now, seen, on_air);
        let command = order.map(|order| open.ordered(order));
        let chosen = open.sound.chosen();
        self.playback.mute = chosen.mute;
        let volume = chosen.volume.into();
        if self.prefs.player_volume != volume {
            self.prefs.player_volume = volume;
            self.playback.unsaved = Some(now);
        }
        command
    }

    /// The volume chosen, once it is time, or at once when quitting.
    pub(in super::super) fn save_player_volume(&mut self, quitting: bool) -> Option<Command> {
        let left = self.playback.volume_saved_in(self.storage.clock.now())?;
        if !quitting && left > Duration::ZERO {
            return None;
        }
        self.playback.unsaved = None;
        Some(self.save_audio())
    }
}
