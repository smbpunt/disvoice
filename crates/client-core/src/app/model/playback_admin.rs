//! Music and videos in the admin menu: right to launch in a channel (F541)
//! and switch of the whole server (F542). The display follows the server
//! only, whether the change came from here or from the configuration file.
//! State of the music program too (F546): asked for when the "Server" tab
//! opens, then told at each change.

use disvoice_protocol::{ChannelId, ClientMessage, FeatureState, PlaybackPolicy, PlaybackRequest};

use super::AppModel;
use super::admin::Request;
use crate::app::command::{Command, Purpose};
use crate::app::intent::AdminTab;
use crate::app::panels::Panel;
use crate::app::states::ServerStates;
use crate::i18n::AdminAction;
use crate::state::rights::ServerRight;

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
    /// Asks how the music program is, the "Server" tab shown.
    pub(super) fn ask_music_program(&self, states: &dyn ServerStates) -> Option<Command> {
        let server = match &self.panel {
            Some(Panel::Admin(panel)) if panel.tab == AdminTab::Server => panel.server,
            Some(_) | None => return None,
        };
        let admin = states.state(server)?.may(ServerRight::Administer);
        admin.then_some(Command::Request {
            server,
            message: ClientMessage::Playback(PlaybackRequest::GetPlaybackStatus),
            purpose: Purpose::Admin(AdminAction::PlaybackStatus),
        })
    }
}
