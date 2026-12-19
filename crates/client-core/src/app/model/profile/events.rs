//! Server events seen by the "Profile" tab: the shown server disconnects
//! (another connected one is shown), reconnects (my profile is read
//! again), or changes my profile (rename, picture, moderation). The parts
//! the server disables are read from its state at each display (F305).

use disvoice_protocol::{ProfileEvent, ServerMessage};

use super::super::super::command::Command;
use super::super::super::states::ServerStates;
use super::super::AppModel;
use super::{profile_page, shown};
use crate::servers::{ServerEvent, ServerEventKind, ServerId};

impl AppModel {
    /// Server event, after the rest of the model; nothing if the tab is
    /// closed.
    pub(in crate::app::model) fn profile_page_event(
        &mut self,
        event: &ServerEvent,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let Some(page) = profile_page(&mut self.panel) else {
            return Vec::new();
        };
        let shown_server = page.server();
        if let (Some(mine), Some(state)) = (page.mine_on(event.server), states.state(event.server))
        {
            mine.features = state.profile_features();
        }
        match (&event.kind, shown_server) {
            // No server shown: the first one connected is.
            (ServerEventKind::Synchronized, None) => self.profile_opened(states),
            (ServerEventKind::Synchronized, Some(server)) if server == event.server => {
                let mut commands = self.read_mine_again(server, states);
                commands.extend(self.read_blocked(server));
                commands
            }
            (ServerEventKind::Status(_), Some(server)) if server == event.server => {
                self.shown_server_moved(server, states)
            }
            (ServerEventKind::Message(message), Some(server)) if server == event.server => {
                self.my_profile_event(server, message, states)
            }
            (
                ServerEventKind::Synchronized
                | ServerEventKind::Status(_)
                | ServerEventKind::Message(_)
                | ServerEventKind::Voice(_),
                _,
            ) => Vec::new(),
        }
    }

    /// The shown server is no longer connected: another connected one is
    /// shown, or none.
    fn shown_server_moved(&mut self, server: ServerId, states: &dyn ServerStates) -> Vec<Command> {
        if self.connected(states).contains(&server) {
            return Vec::new();
        }
        let next = self.connected(states).first().copied();
        self.show_profile_of(next, states)
    }

    /// An event of the shown server about my profile.
    fn my_profile_event(
        &mut self,
        server: ServerId,
        message: &ServerMessage,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let ServerMessage::Profile(event) = message else {
            return Vec::new();
        };
        let Some(me) = states.state(server).map(|state| state.user_id()) else {
            return Vec::new();
        };
        match event {
            ProfileEvent::NicknameChanged { user_id, nickname } if *user_id == me => {
                if let Some(mine) = shown(&mut self.panel, server) {
                    mine.renamed(nickname, &mut self.revisions);
                }
                Vec::new()
            }
            ProfileEvent::AvatarChanged { user_id, avatar } if *user_id == me => {
                if let Some(profile) =
                    shown(&mut self.panel, server).and_then(|mine| mine.read_mut())
                {
                    profile.avatar.clone_from(avatar);
                }
                Vec::new()
            }
            // My tagline or my links changed, by me or by an admin.
            ProfileEvent::ProfileChanged { user_id } if *user_id == me => {
                self.read_mine_again(server, states)
            }
            ProfileEvent::ProfileModerated { .. } => self.read_mine_again(server, states),
            ProfileEvent::NicknameChanged { .. }
            | ProfileEvent::AvatarChanged { .. }
            | ProfileEvent::ProfileChanged { .. }
            | ProfileEvent::StatusChanged { .. }
            | ProfileEvent::Profile { .. }
            | ProfileEvent::ProfileFeaturesChanged { .. }
            | ProfileEvent::MemberCountChanged { .. } => Vec::new(),
        }
    }
}
