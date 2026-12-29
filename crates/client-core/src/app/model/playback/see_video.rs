//! From the note of a video to the video (F539): to its call, or to the window
//! it is watched in. Nothing is launched there, nor watched (F530).

use disvoice_protocol::MessageId;

use super::super::super::command::Command;
use super::super::super::states::ServerStates;
use super::super::AppModel;
use super::player;
use crate::player::{PlayerCommand, PlayerWindow};
use crate::servers::ServerId;

impl AppModel {
    /// Nothing once the video of this note is over: joining its channel would
    /// show none.
    pub(super) fn see_video(
        &mut self,
        server: ServerId,
        note: MessageId,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let state = states.state(server);
        let channel = state.and_then(|state| state.video_of_note(note));
        let Some(channel) = channel.filter(|_| self.selected() == Some(server)) else {
            return Vec::new();
        };
        let window = PlayerWindow::from(self.playback.place());
        let apart = window != PlayerWindow::Main && self.watches_a_video(states);
        if apart && states.active_voice() == Some((server, channel)) {
            return vec![player(PlayerCommand::Front(window))];
        }
        self.join_voice(channel, states)
    }
}
