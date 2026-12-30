//! What the tests of the interface need to draw the administration page.

use disvoice_protocol::ChannelId;

use super::super::super::model::AppModel;
use super::super::super::states::ServerStates;
use super::super::super::themes::Themes;
use super::super::super::time::TimeZoneChoice;
use super::super::types::AppView;
use crate::address::ServerAddress;
use crate::fingerprint::Fingerprint;
use crate::server_list::ServerList;
use crate::servers::ServerId;
use crate::state::ServerState;

/// No server at all.
struct Nothing;

impl ServerStates for Nothing {
    fn state(&self, _: ServerId) -> Option<&ServerState> {
        None
    }

    fn active_voice(&self) -> Option<(ServerId, ChannelId)> {
        None
    }

    fn pinned(&self, _: &ServerAddress) -> Option<Fingerprint> {
        None
    }

    fn files_open(&self, _: ServerId) -> bool {
        false
    }
}

impl AppView {
    /// The screen of a first launch, for the tests of the interface; `None`
    /// without a theme.
    pub fn for_interface_tests() -> Option<Self> {
        let themes = Themes::load().ok()?;
        let model = AppModel::new(ServerList::default(), TimeZoneChoice::Fixed(0), themes);
        Some(model.view(&Nothing))
    }
}
