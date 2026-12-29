//! The choice to watch the videos of my voice channel (F530), the agreement it
//! needs (F531), and what the server is told of it.

use disvoice_protocol::{PlaybackEntryId, PlaybackRequest};

use super::super::super::command::Command;
use super::super::super::interface_prefs::YoutubeAgreement;
use super::super::super::playback;
use super::super::super::states::ServerStates;
use super::super::AppModel;
use super::super::share_viewer::ViewerPlace;
use super::{Component, Watch, player, request, video_of};
use crate::player::PlayerCommand;

impl AppModel {
    /// F530: nothing opens without this click; F531: nor without the
    /// agreement.
    pub(super) fn watch_playback(&mut self, states: &dyn ServerStates) -> Vec<Command> {
        let Some(place) = self.voice_place(states) else {
            return Vec::new();
        };
        let usable = match self.playback.component {
            Component::Usable | Component::Faltering => true,
            Component::Missing | Component::NotStarting => false,
        };
        if !usable || video_of(place, states).is_none() {
            return Vec::new();
        }
        match self.interface.youtube {
            YoutubeAgreement::NotGiven => {
                self.playback.asked = Some(place);
                Vec::new()
            }
            YoutubeAgreement::Given => {
                let watched = self.playback.watch.as_mut();
                match watched.filter(|watch| watch.place == place) {
                    // Clicked again after a failure: tried again.
                    Some(watch) => watch.failed = None,
                    None => {
                        self.playback.watch = Some(Watch {
                            place,
                            shown_in: ViewerPlace::Call,
                            player: None,
                            failed: None,
                            alone: None,
                            told: None,
                        });
                    }
                }
                self.follow_playback(states)
            }
        }
    }

    /// The agreement is taken back: the player closes with it.
    pub(super) fn withdraw_agreement(&mut self) -> Vec<Command> {
        self.interface.youtube = YoutubeAgreement::NotGiven;
        let mut commands = vec![Command::SaveInterface(self.interface.clone())];
        commands.extend(self.stop_watching());
        commands
    }

    pub(super) fn agree(&mut self, states: &dyn ServerStates) -> Vec<Command> {
        let Some(asked) = self.playback.asked.take() else {
            return Vec::new();
        };
        self.interface.youtube = YoutubeAgreement::Given;
        let mut commands = vec![Command::SaveInterface(self.interface.clone())];
        // The channel may have been left with the question open.
        if self.voice_place(states) == Some(asked) {
            commands.extend(self.watch_playback(states));
        }
        commands
    }

    pub(super) fn stop_watching(&mut self) -> Vec<Command> {
        let mut commands = self.close_player();
        if let Some(mut watch) = self.playback.watch.take() {
            commands.extend(watch.tell(None));
        }
        commands
    }

    /// Frees the component; the choice to watch stays.
    pub(super) fn close_player(&mut self) -> Vec<Command> {
        let watch = self.playback.watch.as_mut();
        let Some(closed) = watch.and_then(|watch| watch.player.take()) else {
            return Vec::new();
        };
        self.playback.lead = Some(closed.viewer.lead());
        if let Some(watch) = &mut self.playback.watch {
            let alone = closed.viewer.following() == playback::Following::Alone;
            watch.alone = alone.then_some(closed.entry);
        }
        vec![player(PlayerCommand::Close(closed.id))]
    }
}

impl Watch {
    /// The item the server is to know I watch: what to send, if it changed.
    pub(super) fn tell(&mut self, entry: Option<PlaybackEntryId>) -> Option<Command> {
        if self.told == entry {
            return None;
        }
        let (server, _) = self.place;
        let before = std::mem::replace(&mut self.told, entry);
        let message = match (entry, before) {
            // It also ends the one before.
            (Some(entry_id), _) => PlaybackRequest::WatchPlayback { entry_id },
            (None, Some(entry_id)) => PlaybackRequest::UnwatchPlayback { entry_id },
            (None, None) => return None,
        };
        Some(request(server, message))
    }
}
