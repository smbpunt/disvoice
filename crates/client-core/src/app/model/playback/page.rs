//! What the page of the player says (F530 to F536), and what follows.

use super::super::super::command::Command;
use super::super::super::playback;
use super::super::super::states::ServerStates;
use super::super::AppModel;
use super::Component;
use crate::player::{PlayerEvent, PlayerFault, PlayerId};

impl AppModel {
    /// The page says something; one of a player already closed is ignored.
    pub(super) fn player_said(
        &mut self,
        id: PlayerId,
        event: PlayerEvent,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let watch = self.playback.watch.as_mut();
        let open = watch.and_then(|watch| watch.player.as_mut());
        let Some(open) = open.filter(|open| open.id == id) else {
            return Vec::new();
        };
        let now = self.storage.clock.now();
        match event {
            PlayerEvent::Ready { duration } => {
                self.playback.component = Component::Usable;
                // The server first learns that I watch, then what I see; and
                // nothing is heard under a headset muted since the opening.
                let mut commands = self.with_viewer(|viewer| viewer.player_ready(now, duration));
                commands.splice(0..0, self.tell_watched(states));
                let headset = self.prefs.audio.mute;
                let watch = self.playback.watch.as_mut();
                let open = watch.and_then(|watch| watch.player.as_mut());
                let muted = open.and_then(|open| {
                    open.sound.ready(now);
                    open.follow_headset(now, headset)
                });
                commands.splice(0..0, muted);
                commands
            }
            PlayerEvent::Sample(sample) => {
                let mut commands = self.with_viewer(|viewer| viewer.sampled(now, &sample));
                commands.extend(self.sound_seen(sample.sound));
                self.forget_click_needed();
                commands
            }
            PlayerEvent::NeedsClick => {
                open.needs_click = true;
                Vec::new()
            }
            PlayerEvent::Failed(fault) => self.player_failed(fault),
        }
    }

    fn forget_click_needed(&mut self) {
        let watch = self.playback.watch.as_mut();
        if let Some(open) = watch.and_then(|watch| watch.player.as_mut())
            && open.viewer.following() != playback::Following::Starting
        {
            open.needs_click = false;
        }
    }

    /// F536: the component is freed, the choice stays for the next item.
    /// Refused by YouTube, I go on counting among those who watch: the server
    /// skips once all of them are refused. Broken here, I do not watch.
    fn player_failed(&mut self, fault: PlayerFault) -> Vec<Command> {
        let mut commands = Vec::new();
        if let Some(watch) = &mut self.playback.watch
            && let Some(open) = &watch.player
        {
            let entry = open.entry;
            watch.failed = Some((entry, fault));
            commands.extend(match fault {
                PlayerFault::Refused => watch.tell(Some(entry)),
                PlayerFault::Broken | PlayerFault::NotStarted => watch.tell(None),
            });
        }
        commands.extend(self.with_viewer(|viewer| viewer.failed(fault)));
        commands.extend(self.close_player());
        if fault == PlayerFault::NotStarted {
            commands.extend(self.component_not_started());
        }
        commands
    }

    /// F538: "Watch" is greyed, for the next videos too; the first time, it may
    /// only have been slow, and is offered again.
    fn component_not_started(&mut self) -> Vec<Command> {
        if self.playback.component == Component::Usable {
            self.playback.component = Component::Faltering;
            return Vec::new();
        }
        self.playback.component = Component::NotStarting;
        self.stop_watching()
    }

    /// The server refused a request of the player (a gesture I no longer had
    /// the right to): back to what all see.
    pub(in super::super) fn playback_refused(&mut self) -> Vec<Command> {
        let now = self.storage.clock.now();
        let watch = self.playback.watch.as_ref();
        let Some(heard) = watch.and_then(|watch| Some(watch.player.as_ref()?.heard)) else {
            return Vec::new();
        };
        self.with_viewer(|viewer| viewer.put_back(now, heard))
    }
}
