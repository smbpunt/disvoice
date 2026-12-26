//! Music and videos in the admin menu: right to launch in a channel (F541)
//! and switch of the whole server (F542). The display follows the server
//! only, whether the change came from here or from the configuration file.
//! State of the music program too (F546): asked for when the "Server" tab
//! opens, then told at each change.

use disvoice_protocol::{
    ChannelId, ClientMessage, FeatureState, PlaybackPolicy, PlaybackRequest, Role,
};

use super::AppModel;
use super::admin::Request;
use crate::app::command::{Command, Purpose};
use crate::app::intent::{AdminIntent, AdminTab};
use crate::app::panels::Panel;
use crate::app::states::ServerStates;
use crate::i18n::AdminAction;
use crate::servers::ServerId;

/// Request that sets who may launch in `channel_id` (F541).
pub(super) fn channel_right(channel_id: ChannelId, policy: PlaybackPolicy) -> Request {
    let request = PlaybackRequest::SetChannelPlayback { channel_id, policy };
    (
        ClientMessage::Playback(request),
        AdminAction::PlaybackPolicy,
    )
}

/// Request that switches the function on or off for the server (F542).
pub(super) fn switch(state: FeatureState) -> Request {
    let request = PlaybackRequest::SetPlaybackEnabled { state };
    (
        ClientMessage::Playback(request),
        AdminAction::PlaybackSwitch,
    )
}

impl AppModel {
    /// Shows the "Server" tab and asks how the music program is.
    pub(super) fn show_server_tab(&mut self, states: &dyn ServerStates) -> Vec<Command> {
        let mut commands = self.admin(AdminIntent::ShowTab(AdminTab::Server), states);
        commands.extend(self.ask_music_program(states));
        commands
    }

    /// Connected again with the tab open: what it says is to be asked again.
    pub(super) fn music_program_after_cut(
        &self,
        server: ServerId,
        states: &dyn ServerStates,
    ) -> Option<Command> {
        match &self.panel {
            Some(Panel::Admin(panel)) if panel.server == server => self.ask_music_program(states),
            Some(_) | None => None,
        }
    }

    fn ask_music_program(&self, states: &dyn ServerStates) -> Option<Command> {
        let server = match &self.panel {
            Some(Panel::Admin(panel)) if panel.tab == AdminTab::Server => panel.server,
            Some(_) | None => return None,
        };
        let admin = states.state(server)?.role() == Role::Admin;
        admin.then_some(Command::Request {
            server,
            message: ClientMessage::Playback(PlaybackRequest::GetPlaybackStatus),
            purpose: Purpose::Admin(AdminAction::PlaybackStatus),
        })
    }
}
