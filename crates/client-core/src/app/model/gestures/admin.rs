//! The gestures of the administration page.
//!
//! Names of the categories and of the channels, changed by their pencil, and
//! what their trash takes away (F573, F574): where the "Channels" tab lets
//! them change, what a name may be and who saves it. The gestures themselves
//! are in the other modules of [`super`].
//!
//! Also the name of the server, and what takes two presses in the "Server",
//! "Link previews" and "Theme" tabs.

use disvoice_protocol::{
    CategoryName, ChannelName, ClientMessage, PreviewDomain, ServerAccess, ServerName, ThemeId,
};

use super::super::super::command::{Command, Purpose};
use super::super::super::inline_edit::{EditTarget, Judged};
use super::super::super::intent::{AdminTab, AdminTarget, DomainList};
use super::super::super::panels::Panel;
use super::super::super::panels::previews::domains;
use super::super::super::states::ServerStates;
use super::super::{AppModel, Slot};
use crate::i18n::{
    AdminAction, AdminLabel, AdminText, ConnectionText, GestureLabel, Notice, Translated,
};
use crate::servers::{RequestError, ServerId};
use crate::state::ServerState;

impl AppModel {
    /// Is the "Channels" tab of `server` on screen, with nothing over it?
    pub(in super::super) fn channels_tab_in_front(&self, server: ServerId) -> bool {
        self.admin_tab_in_front(server, AdminTab::Channels)
    }

    /// Is this tab of `server` on screen, with nothing over it?
    pub(in super::super) fn admin_tab_in_front(&self, server: ServerId, tab: AdminTab) -> bool {
        let shown = match &self.panel {
            Some(Panel::Admin(panel)) => {
                panel.server == server && panel.tab == tab && panel.tab_in_sight()
            }
            Some(_) | None => false,
        };
        shown && self.modals.front().is_none() && self.form.is_none() && self.launcher.is_none()
    }

    /// May this category or channel be renamed or deleted now?
    pub(in super::super) fn may_change_place(
        &self,
        server: ServerId,
        place: AdminTarget,
        states: &dyn ServerStates,
    ) -> bool {
        self.place_to_rename(server, place, states).is_some()
    }

    /// Its name, where it may be changed.
    pub(in super::super) fn place_to_rename(
        &self,
        server: ServerId,
        place: AdminTarget,
        states: &dyn ServerStates,
    ) -> Option<String> {
        if !self.channels_tab_in_front(server) || self.admin_page_waits() {
            return None;
        }
        name_of(states.state(server)?, place)
    }

    /// For its open field: does it still exist, and is it on screen?
    pub(super) fn place_row(
        &self,
        server: ServerId,
        place: AdminTarget,
        states: &dyn ServerStates,
    ) -> (bool, bool) {
        (
            self.knows_place(server, place, states),
            self.channels_tab_in_front(server),
        )
    }

    /// Does it still exist, as far as `server` last said?
    fn knows_place(&self, server: ServerId, place: AdminTarget, states: &dyn ServerStates) -> bool {
        self.slot(server).is_some()
            && states
                .state(server)
                .is_none_or(|state| name_of(state, place).is_some())
    }

    /// Sends an acceptable name; the field waits for the answer. Nothing
    /// leaves while the server is away: the field and its text stay (F579).
    pub(in super::super) fn save_place(
        &mut self,
        server: ServerId,
        place: AdminTarget,
        name: String,
    ) -> Vec<Command> {
        if !self.slot(server).is_some_and(Slot::is_online) {
            return Vec::new();
        }
        let Some(message) = rename(place, &name) else {
            return Vec::new();
        };
        let ticket = self.revisions.next();
        if let Some(edit) = self.gestures.edit.as_mut() {
            edit.sent(ticket, name);
        }
        vec![Command::Request {
            server,
            message,
            purpose: Purpose::Rename(EditTarget::Place(server, place), ticket),
        }]
    }

    /// The field leaves with a name that could not go, its server away: said.
    pub(in super::super) fn say_unsaved_name(&mut self) {
        let edit = self.gestures.edit.as_ref();
        let kept = edit.filter(|edit| !edit.is_sent()).map(|edit| &edit.target);
        if let Some(
            EditTarget::Place(..)
            | EditTarget::Role(..)
            | EditTarget::Gif(..)
            | EditTarget::ServerName(_)
            | EditTarget::Nickname(..),
        ) = kept
        {
            self.say(|_| GestureLabel::NameUnsaved);
        }
    }

    /// Refusal of a name whose field is gone: in the banner (F568).
    pub(in super::super) fn place_name_failed(&mut self, error: &RequestError) {
        self.rename_failed(AdminAction::Rename, error);
    }

    fn rename_failed(&mut self, action: AdminAction, error: &RequestError) {
        let zone = self.zone;
        self.tell(Notice::new(|lang| {
            let reason = ConnectionText::Request(error.clone(), zone).text(lang);
            AdminText::Failed { action, reason }
        }));
    }

    /// The name of the server, where it may be changed.
    pub(in super::super) fn server_to_rename(
        &self,
        server: ServerId,
        states: &dyn ServerStates,
    ) -> Option<String> {
        let state = self.tab_to_change(server, AdminTab::Server, states)?;
        Some(state.name().to_string())
    }

    /// The server as last told, where this tab of it may change it now.
    pub(super) fn tab_to_change<'a>(
        &self,
        server: ServerId,
        tab: AdminTab,
        states: &'a dyn ServerStates,
    ) -> Option<&'a ServerState> {
        let front = self.admin_tab_in_front(server, tab) && !self.admin_page_waits();
        front.then(|| states.state(server))?
    }

    /// Sends an acceptable name of the server; the field waits for the answer.
    /// Nothing leaves while the server is away (F579).
    pub(in super::super) fn save_server_name(
        &mut self,
        server: ServerId,
        name: String,
    ) -> Vec<Command> {
        let online = self.slot(server).is_some_and(Slot::is_online);
        let (true, Ok(valid)) = (online, ServerName::new(&name)) else {
            return Vec::new();
        };
        let ticket = self.name_leaves(name);
        vec![Command::Request {
            server,
            message: ClientMessage::SetServerName { name: valid },
            purpose: Purpose::Rename(EditTarget::ServerName(server), ticket),
        }]
    }

    pub(in super::super) fn server_name_failed(&mut self, error: &RequestError) {
        self.rename_failed(AdminAction::RenameServer, error);
    }

    /// Is there still a password to erase?
    pub(super) fn password_waits(&self, server: ServerId, states: &dyn ServerStates) -> bool {
        let state = self.tab_to_change(server, AdminTab::Server, states);
        state.is_some_and(|state| state.access() == ServerAccess::PasswordProtected)
    }

    /// Is the domain still in its list, no removal of it on its way?
    pub(super) fn domain_waits(
        &self,
        server: ServerId,
        (list, domain): (DomainList, &PreviewDomain),
        states: &dyn ServerStates,
    ) -> bool {
        let state = self.tab_to_change(server, AdminTab::LinkPreviews, states);
        let Some(told) = state.and_then(ServerState::link_preview_settings) else {
            return false;
        };
        let sent = match &self.panel {
            Some(Panel::Admin(panel)) => panel.previews.pending(),
            Some(_) | None => None,
        };
        let names = domains(sent.unwrap_or(told), list);
        names.as_slice().contains(domain)
    }

    /// Is it still the theme of the server, with nothing in progress?
    pub(super) fn theme_waits(
        &self,
        server: ServerId,
        theme: ThemeId,
        states: &dyn ServerStates,
    ) -> bool {
        let state = self.tab_to_change(server, AdminTab::Theme, states);
        let work = self.admin_themes.get(server);
        state.and_then(ServerState::server_theme) == Some(theme)
            && !work.is_some_and(|work| work.step.busy())
    }

    /// Closes the field open on the administration page; `false` without one.
    pub(in super::super) fn close_page_field(&mut self) -> bool {
        match self.panel.as_mut() {
            Some(Panel::Admin(panel)) => panel.cancel_field(),
            Some(_) | None => false,
        }
    }
}

/// What is typed, as it would be saved.
pub(in super::super) fn judged(place: AdminTarget, typed: &str) -> Judged {
    let typed = typed.trim();
    match rename(place, typed) {
        Some(_) => Ok(typed.to_owned()),
        None => Err(Translated::new(|lang| {
            AdminLabel::NameRule.text(lang).to_owned()
        })),
    }
}

/// The same for the name of the server.
pub(in super::super) fn judged_server(typed: &str) -> Judged {
    match ServerName::new(typed.trim()) {
        Ok(name) => Ok(name.to_string()),
        Err(_) => Err(Translated::new(|lang| {
            AdminLabel::ServerNameRule.text(lang).to_owned()
        })),
    }
}

/// The request that gives `name`, if the protocol takes it.
fn rename(place: AdminTarget, name: &str) -> Option<ClientMessage> {
    let message = match place {
        AdminTarget::Category(category_id) => {
            CategoryName::new(name).map(|name| ClientMessage::RenameCategory { category_id, name })
        }
        AdminTarget::Channel(channel_id) => {
            ChannelName::new(name).map(|name| ClientMessage::RenameChannel { channel_id, name })
        }
    };
    message.ok()
}

/// Current name of a category or a channel; `None` if it no longer exists.
pub(in super::super) fn name_of(state: &ServerState, place: AdminTarget) -> Option<String> {
    match place {
        AdminTarget::Category(id) => state
            .categories()
            .iter()
            .find(|category| category.id == id)
            .map(|category| category.name.to_string()),
        AdminTarget::Channel(id) => state.channel(id).map(|channel| channel.name.to_string()),
    }
}
