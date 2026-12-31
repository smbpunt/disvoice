//! What the player depends on, read from the model and the server states: is
//! it seen (F533), who controls (F522).

use super::super::super::playback::{self, Control, Controller};
use super::super::super::states::ServerStates;
use super::super::super::video_plan::{PlayerHidden, PlayerScene, player_hidden};
use super::super::AppModel;
use super::video_of;
use crate::state::playback::PlayingNow;

impl AppModel {
    /// Why the player is off the screen; `None`, it is on it or could be.
    pub(crate) fn player_hidden(&self, states: &dyn ServerStates) -> Option<PlayerHidden> {
        let window = self.playback.place().into();
        let room = self.playback.rooms.get(&window);
        let player = PlayerScene {
            carrier: self.player_carrier(),
            room: room.copied().unwrap_or_default(),
        };
        player_hidden(&self.scene(states), player)
    }

    /// Does a video play here (F489)?
    pub(crate) fn video_plays(&self) -> bool {
        let watch = self.playback.watch.as_ref();
        let open = watch.and_then(|watch| watch.player.as_ref());
        open.is_some_and(|open| open.viewer.plays())
    }

    /// F522, for the item that plays.
    pub(super) fn control(&self, playing: &PlayingNow, states: &dyn ServerStates) -> Control {
        let place = states.active_voice();
        let state = place.and_then(|(server, channel)| Some((states.state(server)?, channel)));
        state.map_or(Control::Others, |(state, channel)| {
            let present = state.voice_participants(channel);
            let requester = playing.entry.requester.user_id;
            playback::control(Controller::of(state, channel), requester, &present)
        })
    }

    /// Does the channel I watch play a video now?
    pub(crate) fn watches_a_video(&self, states: &dyn ServerStates) -> bool {
        let watch = self.playback.watch.as_ref();
        watch.is_some_and(|watch| video_of(watch.place, states).is_some())
    }
}
