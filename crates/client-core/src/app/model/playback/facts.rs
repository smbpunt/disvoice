//! What the player depends on, read from the model and the server states: is
//! it seen (F533), who controls (F522), how loud (F526).

use disvoice_protocol::Role;

use super::super::super::playback::{self, Control, Heard};
use super::super::super::states::ServerStates;
use super::super::super::video_plan::{PlayerHidden, PlayerScene, player_hidden};
use super::super::AppModel;
use super::super::priority::duck;
use super::video_of;
use crate::player::PlayerVolume;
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
        let (me, present) = state.map_or(((None, Role::Member), Vec::new()), |(state, channel)| {
            let me = (Some(state.user_id()), state.role());
            (me, state.voice_participants(channel))
        });
        match me {
            (Some(user), role) => {
                playback::control((user, role), playing.entry.requester.user_id, &present)
            }
            (None, _) => Control::Others,
        }
    }

    /// Keeps the common volume of my channel, as long as its queue is known.
    pub(super) fn hear_common_volume(&mut self, states: &dyn ServerStates) {
        let Some(place) = states.active_voice() else {
            self.playback.common = None;
            return;
        };
        let state = states.state(place.0);
        if let Some(queue) = state.and_then(|state| state.playback_queue(place.1)) {
            self.playback.common = Some((place, queue.volume));
        }
    }

    /// Does the channel I watch play a video now?
    pub(crate) fn watches_a_video(&self, states: &dyn ServerStates) -> bool {
        let watch = self.playback.watch.as_ref();
        watch.is_some_and(|watch| video_of(watch.place, states).is_some())
    }

    /// Level of the playback of my channel (F526), from 0 to 1: that of the
    /// player, and of the music.
    pub(crate) fn playback_level(&self, states: &dyn ServerStates) -> f32 {
        let place = states.active_voice();
        let common = self.playback.common;
        let common = common.filter(|(of, _)| Some(*of) == place);
        playback::heard_level(Heard {
            common: common.map(|(_, volume)| volume).unwrap_or_default(),
            mine: self.prefs.playback_volume,
            priority: duck(states).share_level(),
            headset: self.prefs.audio.mute,
        })
    }

    pub(super) fn player_volume(&self, states: &dyn ServerStates) -> PlayerVolume {
        PlayerVolume::from_level(self.playback_level(states))
    }
}
