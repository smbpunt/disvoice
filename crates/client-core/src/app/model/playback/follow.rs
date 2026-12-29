//! The player follows what the channel plays and what is on screen (F530,
//! F533): opened, shown, paused and taken off, freed after a minute; and the
//! server is told what my player shows (F534).

use std::time::{Duration, Instant};

use super::super::super::command::Command;
use super::super::super::playback::{Control, Viewer, ViewerSound};
use super::super::super::states::ServerStates;
use super::super::AppModel;
use super::{Player, player, video_of};
use crate::player::{
    PlayerCommand, PlayerFault, PlayerId, PlayerOrder, PlayerSetup, PlayerShown, PlayerWindow,
};
use crate::state::playback::PlayingNow;

impl AppModel {
    /// After each action or event: the player follows what the channel plays
    /// and what is on screen.
    pub(crate) fn follow_playback(&mut self, states: &dyn ServerStates) -> Vec<Command> {
        let mut commands = self.follow_player(states);
        commands.splice(0..0, self.follow_share_sound());
        self.follow_bar(states);
        commands
    }

    fn follow_player(&mut self, states: &dyn ServerStates) -> Vec<Command> {
        self.settle_held(states);
        self.settle_queue(states);
        self.settle_clearing(states);
        self.settle_music_card(states);
        self.settle_search(states);
        let lost = &mut self.playback.lost;
        lost.take_if(|(place, _)| states.active_voice() != Some(*place));
        if self.playback.asked.is_some_and(|asked| {
            states.active_voice() != Some(asked) || video_of(asked, states).is_none()
        }) {
            self.playback.asked = None;
        }
        let Some(watch) = &self.playback.watch else {
            return Vec::new();
        };
        let place = watch.place;
        let playing = video_of(place, states);
        // Cut from the server, the player goes on with what it knows. The music
        // says nothing of the videos.
        let over = playing.is_none() && states.state(place.0).is_some();
        if over || states.active_voice() != Some(place) {
            return self.stop_watching();
        }
        let mut commands = Vec::new();
        let entry = playing.map(|playing| playing.entry.entry_id);
        let window = PlayerWindow::from(watch.shown_in);
        let kept = |open: &Player| Some(open.entry) == entry && open.window == window;
        if watch.player.as_ref().is_some_and(|open| !kept(open)) {
            commands.extend(self.close_player());
        }
        // The server forgets who watched an item with the item.
        if let Some(watch) = &mut self.playback.watch {
            watch.failed = watch.failed.filter(|(failed, _)| Some(*failed) == entry);
            watch.told = watch.told.filter(|told| Some(*told) == entry);
        }
        if let Some(playing) = playing {
            commands.extend(self.follow_video(playing, states));
        }
        commands.extend(self.tell_watched(states));
        commands
    }

    /// Opens the player, shows or hides it, gives it the clock and the
    /// headset.
    fn follow_video(&mut self, playing: &PlayingNow, states: &dyn ServerStates) -> Vec<Command> {
        let now = self.storage.clock.now();
        let hidden = self.player_hidden(states).is_some();
        let (control, headset) = (self.control(playing, states), self.prefs.audio.mute);
        let sound = self.new_sound();
        let Some(watch) = &mut self.playback.watch else {
            return Vec::new();
        };
        let window = PlayerWindow::from(watch.shown_in);
        let entry = playing.entry.entry_id;
        let failed = watch.failed.is_some_and(|(failed, _)| failed == entry);
        let mut commands = Vec::new();
        if watch.player.is_none() && !hidden && !failed {
            // F533: the next video opens alone, but never off the screen.
            self.playback.opened += 1;
            let mut open = opened(
                (PlayerId(self.playback.opened), window),
                playing,
                (control, sound, self.playback.lead),
            );
            if watch.alone == Some(entry) {
                open.viewer.stay_alone();
            }
            let setup = PlayerSetup {
                video: playing.entry.video_id.clone(),
                sound: open.sound.opening(),
            };
            commands.push(player(PlayerCommand::Open(open.id, window, setup)));
            commands.push(player(PlayerCommand::Show(open.id, PlayerShown::Shown)));
            watch.player = Some(open);
            return commands;
        }
        let Some(open) = &mut watch.player else {
            return commands;
        };
        open.viewer.set_control(control);
        commands.extend(open.follow_headset(now, headset));
        if open.heard != playing.clock {
            open.heard = playing.clock;
            let duration = playing.entry.duration_ms;
            commands.extend(
                self.with_viewer(|viewer| viewer.clock_heard(now, playing.clock, duration)),
            );
        }
        commands.extend(self.show_player(now, hidden));
        commands
    }

    /// F533: paused then taken off; F530: freed after a minute.
    fn show_player(&mut self, now: Instant, hide: bool) -> Vec<Command> {
        let watch = self.playback.watch.as_mut();
        let Some(open) = watch.and_then(|watch| watch.player.as_mut()) else {
            return Vec::new();
        };
        if open.freed_in(now) == Some(Duration::ZERO) && hide {
            return self.close_player();
        }
        if open.hidden.is_some() == hide {
            return Vec::new();
        }
        open.hidden = hide.then_some(now);
        let shown = if hide {
            PlayerShown::Hidden
        } else {
            PlayerShown::Shown
        };
        let show = player(PlayerCommand::Show(open.id, shown));
        let mut commands = self.with_viewer(|viewer| viewer.set_shown(now, shown));
        let first = if hide { commands.len() } else { 0 };
        commands.insert(first, show);
        commands
    }

    /// The server learns that my player shows this item, or no longer does
    /// (F534): only from the channel, the only place it takes it from. After
    /// a cut, it has forgotten.
    pub(super) fn tell_watched(&mut self, states: &dyn ServerStates) -> Vec<Command> {
        let Some(watch) = &mut self.playback.watch else {
            return Vec::new();
        };
        let (server, channel) = watch.place;
        let state = states.state(server);
        if state.is_none_or(|state| state.active_voice_channel() != Some(channel)) {
            watch.told = None;
            return Vec::new();
        }
        let Some(open) = &watch.player else {
            // Refused: still among those who watch, until the next item.
            let refused = matches!(watch.failed, Some((_, PlayerFault::Refused)));
            let kept = watch.told.filter(|_| refused);
            return watch.tell(kept).into_iter().collect();
        };
        let shown = open.viewer.is_ready() && open.hidden.is_none();
        let entry = shown.then_some(open.entry);
        watch.tell(entry).into_iter().collect()
    }

    /// Time left before the player has something to do by itself: nothing, no
    /// wake-up.
    pub(crate) fn playback_due_in(&self) -> Option<Duration> {
        let now = self.storage.clock.now();
        let watch = self.playback.watch.as_ref();
        let open = watch.and_then(|watch| watch.player.as_ref());
        let due = open.map(|open| [open.poll_in(now), open.freed_in(now)]);
        let due = due.into_iter().flatten().flatten();
        due.chain(self.share_sound_back_in(now))
            .chain(self.playback.volume_saved_in(now))
            .chain(self.playback.bar_leaves_in(now))
            .min()
    }

    /// That time is over: the page is asked where it is, the component is freed,
    /// my share is heard again, the volume chosen is saved, or the bar of the
    /// fullscreen only has to be drawn no more.
    pub(crate) fn playback_tick(&mut self, states: &dyn ServerStates) -> Vec<Command> {
        let now = self.storage.clock.now();
        let mut commands: Vec<_> = self.save_player_volume(false).into_iter().collect();
        let mut due = self.share_sound_back_in(now);
        let watch = self.playback.watch.as_mut();
        if let Some(open) = watch.and_then(|watch| watch.player.as_mut()) {
            if open.poll_in(now) == Some(Duration::ZERO) {
                open.polled = Some(now);
                commands.push(player(PlayerCommand::Order(open.id, PlayerOrder::Sample)));
            }
            due = due.into_iter().chain(open.freed_in(now)).min();
        }
        if due == Some(Duration::ZERO) {
            commands.extend(self.follow_playback(states));
        }
        commands
    }
}

fn opened(
    (id, window): (PlayerId, PlayerWindow),
    playing: &PlayingNow,
    (control, sound, lead): (Control, ViewerSound, Option<f64>),
) -> Player {
    Player {
        id,
        entry: playing.entry.entry_id,
        window,
        viewer: Viewer::new(playing.clock, playing.entry.duration_ms, control, lead),
        heard: playing.clock,
        sound,
        hidden: None,
        needs_click: false,
        polled: None,
    }
}
