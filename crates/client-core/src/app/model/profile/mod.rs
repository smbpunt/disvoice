//! "Profile" tab, model side (F304): the connected server whose profile is
//! shown, my profile read with `fetch_profile`, the parts saved (nickname,
//! tagline, links, picture), the automatic absence (F288). What the
//! server disables is neither shown nor sent (F305); the server judges
//! the rest, its refusals are said in the tab.

mod answers;
mod events;
mod leave;
mod photo;
mod save;

use disvoice_protocol::{ClientMessage, ProfileFeatures, ProfileLink, ProfileRequest, UserId};

use super::super::command::{Asked, Command};
use super::super::intent::{Field, ProfileIntent};
use super::super::panels::Panel;
use super::super::panels::profile::{
    MyProfile, PartState, ProfileField, ProfilePage, Reading, SAVED_SHOWN,
};
use super::super::panels::settings::SettingsPage;
use super::super::states::ServerStates;
use super::AppModel;
use crate::presence::{AutoAway, AwayDelay};
use crate::servers::ServerId;
pub(super) use answers::{request_text, transfer_text, upload_gone};
pub(crate) use photo::ProfileWork;
pub(super) use photo::upload_order;

impl AppModel {
    /// Actions of the "Profile" tab.
    pub(super) fn profile_page_intent(
        &mut self,
        action: ProfileIntent,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        match action {
            ProfileIntent::ChooseServer(server) => self.show_profile_of(Some(server), states),
            ProfileIntent::SaveNickname => self.save_nickname(states),
            ProfileIntent::SaveTagline => self.save_tagline(states),
            ProfileIntent::ChooseSite(site) => {
                if let Some(mine) = profile_page(&mut self.panel).and_then(shown_mut) {
                    mine.site = site;
                    mine.link_error = None;
                }
                Vec::new()
            }
            ProfileIntent::AddLink => self.add_link(states),
            ProfileIntent::RemoveLink(server, link) => self.remove_link(server, &link, states),
            ProfileIntent::PhotoChosen(path) => self.photo_chosen(path, states),
            ProfileIntent::SavePhoto => self.save_photo(states),
            ProfileIntent::CancelPhoto => self.cancel_photo(),
            ProfileIntent::RemovePhoto => self.ask_my_photo_removal(states),
            ProfileIntent::ConfirmRemovePhoto => self.remove_photo(states),
            ProfileIntent::CancelRemovePhoto => {
                if let Some(mine) = profile_page(&mut self.panel).and_then(shown_mut) {
                    mine.confirm_removal = false;
                }
                Vec::new()
            }
            ProfileIntent::ToggleAutoAway => self.set_away(None),
            ProfileIntent::SetAwayDelay(delay) => self.set_away(Some(delay)),
            ProfileIntent::RetryProfile => self.retry_profile(states),
            ProfileIntent::ToggleRefuseDirect => self.toggle_refuse_direct(states),
            ProfileIntent::SetNickname { .. }
            | ProfileIntent::DismissNicknameNote(_)
            | ProfileIntent::ToggleStatusMenu
            | ProfileIntent::ChooseStatus(_) => Vec::new(),
        }
    }

    /// The "Profile" tab opens on the displayed server if it is
    /// connected, otherwise on the first connected one (C1).
    pub(super) fn profile_opened(&mut self, states: &dyn ServerStates) -> Vec<Command> {
        self.profile_opened_on(self.selected(), states)
    }

    /// The "Profile" tab opens on `server` if it is connected, otherwise
    /// on the first connected one.
    pub(super) fn profile_opened_on(
        &mut self,
        server: Option<ServerId>,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let connected = self.connected(states);
        let wanted = server.filter(|server| connected.contains(server));
        let server = wanted.or_else(|| connected.first().copied());
        self.show_profile_of(server, states)
    }

    /// Connected and synchronized servers, in the order of the list.
    pub(crate) fn connected(&self, states: &dyn ServerStates) -> Vec<ServerId> {
        self.slots
            .iter()
            .filter(|slot| slot.is_online() && states.state(slot.id).is_some())
            .map(|slot| slot.id)
            .collect()
    }

    /// Shows my profile on `server` (none: no server connected), read
    /// again from the server; what was typed for another is forgotten.
    fn show_profile_of(
        &mut self,
        server: Option<ServerId>,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let Some(page) = profile_page(&mut self.panel) else {
            return Vec::new();
        };
        let state = server.and_then(|server| Some((server, states.state(server)?)));
        let Some((server, state)) = state.filter(|(server, _)| {
            self.slots
                .iter()
                .any(|slot| slot.id == *server && slot.is_online())
        }) else {
            page.mine = None;
            return Vec::new();
        };
        if page.server() == Some(server) {
            return Vec::new();
        }
        let ticket = self.revisions.next();
        let shown = (state.nickname().as_str(), state.profile_features());
        page.mine = Some((server, MyProfile::new(ticket, shown, &mut self.revisions)));
        let mut commands = vec![fetch_mine(server, state.user_id(), ticket)];
        commands.extend(self.read_blocked(server));
        commands
    }

    /// Reads my profile on the shown server again, if it is `server`.
    fn read_mine_again(&mut self, server: ServerId, states: &dyn ServerStates) -> Vec<Command> {
        let Some(me) = states.state(server).map(|state| state.user_id()) else {
            return Vec::new();
        };
        let Some(mine) = profile_page(&mut self.panel).and_then(|page| page.mine_on(server)) else {
            return Vec::new();
        };
        mine.ticket = self.revisions.next();
        vec![fetch_mine(server, me, mine.ticket)]
    }

    /// "Retry" after a failed reading of my profile.
    fn retry_profile(&mut self, states: &dyn ServerStates) -> Vec<Command> {
        let Some(mine) = profile_page(&mut self.panel).and_then(shown_mut) else {
            return Vec::new();
        };
        if !matches!(mine.reading, Reading::Failed(_)) {
            return Vec::new();
        }
        mine.reading = Reading::Pending;
        let Some(server) = profile_page(&mut self.panel).and_then(|page| page.server()) else {
            return Vec::new();
        };
        let mut commands = self.read_mine_again(server, states);
        commands.extend(self.read_blocked(server));
        commands
    }

    /// The text of a field of the tab changed.
    pub(super) fn profile_typed(&mut self, field: Field, text: String) {
        if let (Some(page), Some(field)) = (profile_page(&mut self.panel), ProfileField::of(field))
        {
            page.edit(field, text);
        }
    }

    /// Is « Enregistré ✓ » shown next to a part? While so, the engine
    /// refreshes the screen, which takes it away after two seconds (F376).
    pub(crate) fn saved_shown(&self) -> bool {
        let now = self.storage.clock.now();
        let Some((_, mine)) = page_shown(self.panel.as_ref()).and_then(|page| page.mine.as_ref())
        else {
            return false;
        };
        let parts = &mine.parts;
        [
            &parts.nickname,
            &parts.tagline,
            &parts.links,
            &parts.photo,
            &mine.direct.policy,
        ]
        .into_iter()
        .any(|state| matches!(state, PartState::Saved(at) if now < *at + SAVED_SHOWN))
    }

    /// Checks or unchecks "Go away automatically" (`None`), or sets its
    /// delay (F288); impossible without an idle source (F292).
    fn set_away(&mut self, delay: Option<AwayDelay>) -> Vec<Command> {
        if !self.presence.supported {
            return Vec::new();
        }
        match delay {
            Some(delay) => self.interface.away_delay = delay,
            None => {
                self.interface.auto_away = match self.interface.auto_away {
                    AutoAway::On => AutoAway::Off,
                    AutoAway::Off => AutoAway::On,
                }
            }
        }
        vec![Command::SaveInterface(self.interface.clone())]
    }
}

/// `fetch_profile` of my own profile, answered to me alone.
fn fetch_mine(server: ServerId, me: UserId, ticket: u64) -> Command {
    Command::Ask {
        server,
        message: ClientMessage::Profile(ProfileRequest::FetchProfile { user_id: me }),
        asked: Asked::MyProfile(ticket),
    }
}

/// The "Profile" tab, if it is the one displayed, to read.
fn page_shown(panel: Option<&Panel>) -> Option<&ProfilePage> {
    let Some(Panel::Settings(settings)) = panel else {
        return None;
    };
    match &settings.page {
        SettingsPage::Profile(page) => Some(page),
        SettingsPage::Audio
        | SettingsPage::Shortcuts(_)
        | SettingsPage::Notifications
        | SettingsPage::Appearance
        | SettingsPage::About => None,
    }
}

/// Is this link of my profile on `server` in the list on screen (F569)?
pub(super) fn link_shown(panel: Option<&Panel>, server: ServerId, link: &ProfileLink) -> bool {
    page_shown(panel)
        .and_then(|page| page.mine.as_ref())
        .is_some_and(|(at, mine)| *at == server && mine.links.contains(link))
}

/// The "Profile" tab, if it is the one displayed.
pub(super) fn profile_page(panel: &mut Option<Panel>) -> Option<&mut ProfilePage> {
    panel.as_mut()?.settings_mut()?.profile_mut()
}

/// What is typed for `server`, if the tab shows it.
fn shown(panel: &mut Option<Panel>, server: ServerId) -> Option<&mut MyProfile> {
    profile_page(panel)?.mine_on(server)
}

/// What is typed for the shown server, if one is shown.
fn shown_mut(page: &mut ProfilePage) -> Option<&mut MyProfile> {
    page.mine.as_mut().map(|(_, mine)| mine)
}

/// Parts the server enables, read from its state (F305, F312); a server
/// without state enables nothing.
fn features(states: &dyn ServerStates, server: ServerId) -> Option<ProfileFeatures> {
    states.state(server).map(|state| state.profile_features())
}
