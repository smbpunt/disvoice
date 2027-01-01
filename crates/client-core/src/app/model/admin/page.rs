//! The administration as a page (F575, F579, F601): its tabs, to whom each is
//! open and what it asks the server for, what happens once I may no longer be
//! there, and its wait while the server is away.

use super::super::super::command::Command;
use super::super::super::intent::{
    AdminChannelIntent, AdminIntent, AdminMemberIntent, AdminSeeAsIntent, AdminTab, GifIntent,
    Intent,
};
use super::super::super::panels::Panel;
use super::super::super::panels::admin::{AdminPanel, ScopePanel};
use super::super::super::states::ServerStates;
use super::super::{AppModel, Slot, storage};
use super::moves::ChannelOrder;
use super::scope_settings;
use crate::i18n::AdminText;
use crate::servers::{ConnectionStatus, ServerId};
use crate::state::ServerState;
use crate::state::rights::ServerRight;

/// The tabs open to me, in the order of the column; without any, I have no
/// administration page.
pub(crate) fn tabs(state: &ServerState) -> impl Iterator<Item = AdminTab> {
    AdminTab::ALL.into_iter().filter(|tab| opens(*tab, state))
}

/// Do I have a right that this tab serves (F601)?
pub(crate) fn opens(tab: AdminTab, state: &ServerState) -> bool {
    match tab {
        AdminTab::Channels => state.may(ServerRight::ManageChannels),
        AdminTab::Members => {
            state.may(ServerRight::ManageMembers) || state.may(ServerRight::GiveRoles)
        }
        AdminTab::Gifs => state.may(ServerRight::ManageGifs),
        AdminTab::Roles
        | AdminTab::Server
        | AdminTab::Storage
        | AdminTab::LinkPreviews
        | AdminTab::Theme => state.may(ServerRight::Administer),
    }
}

impl AppModel {
    /// Shows a tab: what was in progress in the one left closes, what is
    /// typed stays.
    pub(in super::super) fn show_admin_tab(
        &mut self,
        tab: AdminTab,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let Some(panel) = self.admin_page_mut() else {
            return Vec::new();
        };
        let state = states.state(panel.server);
        if state.is_some_and(|state| !opens(tab, state)) {
            return Vec::new();
        }
        panel.leave_tab();
        panel.tab = tab;
        // Open on the tab left, when it was lost: Enter would still choose.
        self.select.close();
        self.read_admin_tab(states)
    }

    /// What the tab shown reads from the server; nothing while it is away,
    /// [`AppModel::admin_page_after_cut`] asks then.
    fn read_admin_tab(&mut self, states: &dyn ServerStates) -> Vec<Command> {
        if self.admin_page_waits() {
            return Vec::new();
        }
        let Some(tab) = self.admin_page_mut().map(|panel| panel.tab) else {
            return Vec::new();
        };
        match tab {
            AdminTab::Server => self.ask_music_program(states).into_iter().collect(),
            AdminTab::LinkPreviews => self.read_preview_settings(states),
            AdminTab::Storage => {
                let asked = &mut self.storage;
                match self.panel.as_mut() {
                    Some(Panel::Admin(panel)) => storage::read(panel, asked),
                    Some(_) | None => Vec::new(),
                }
            }
            // From the state of the server, or by `settle_gifs`.
            AdminTab::Channels | AdminTab::Roles | AdminTab::Gifs | AdminTab::Theme => Vec::new(),
            // Sent by `settle_member_lists`.
            AdminTab::Members => {
                if let Some(panel) = self.admin_page_mut() {
                    panel.members.lists.ask();
                }
                Vec::new()
            }
        }
    }

    /// Connected again with the page open: the tab shown is read again, unless
    /// it was lost meanwhile.
    pub(in super::super) fn admin_page_after_cut(
        &mut self,
        server: ServerId,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let tab = self
            .admin_page_mut()
            .filter(|panel| panel.server == server)
            .map(|panel| panel.tab);
        let open = tab.zip(states.state(server));
        if open.is_some_and(|(tab, state)| opens(tab, state)) {
            self.gifs_after_cut(server);
            self.read_admin_tab(states)
        } else {
            Vec::new()
        }
    }

    /// After an event: the page closes once no tab of it is open to me any
    /// more, or once its link has stopped, kicked and banned included. A
    /// server only away keeps it. A name being typed on it then goes with it:
    /// nothing is sent nor said, so that the banner keeps telling why.
    pub(in super::super) fn settle_admin_page(
        &mut self,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let Some((server, tab)) = self.admin_page_mut().map(|panel| (panel.server, panel.tab))
        else {
            return Vec::new();
        };
        let stopped = self
            .slot(server)
            .is_none_or(|slot| matches!(slot.status, ConnectionStatus::Stopped(_)));
        let state = states.state(server).filter(|_| !stopped);
        let Some((state, first)) = state.and_then(|state| Some((state, tabs(state).next()?)))
        else {
            self.gestures.edit = None;
            self.close_panel();
            return Vec::new();
        };
        let commands = match opens(tab, state) {
            true => Vec::new(),
            false => self.tab_lost((tab, first), states),
        };
        self.settle_channels_tab(state);
        self.settle_roles(state);
        self.close_see_as(state);
        commands
    }

    /// The tab shown is no longer open to me: the first of those left takes its
    /// place, and the banner says so (F601). What was typed is not sent.
    fn tab_lost(
        &mut self,
        (lost, first): (AdminTab, AdminTab),
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        self.gestures.edit = None;
        self.say(|_| AdminText::TabLost(lost));
        self.show_admin_tab(first, states)
    }

    /// What the "Channels" tab shows and is no longer true.
    fn settle_channels_tab(&mut self, state: &ServerState) {
        let Some(panel) = self.admin_page_mut() else {
            return;
        };
        if panel.channels.moving.as_ref() != Some(&ChannelOrder::of(state)) {
            panel.channels.moving = None;
        }
        // The settings of what is gone empty (F583); they are for the admins
        // (F601).
        let open = panel.channels.settings.as_ref().map(ScopePanel::scope);
        if open.is_some_and(|scope| !scope_settings::shown(scope, state)) {
            panel.show_settings(None);
            // One of its dropdowns may be open.
            self.select.close();
        }
    }

    /// Is the page open on a server that is away?
    pub(crate) fn admin_page_waits(&self) -> bool {
        match &self.panel {
            Some(Panel::Admin(panel)) => !self.slot(panel.server).is_some_and(Slot::is_online),
            Some(_) | None => false,
        }
    }

    /// Meanwhile its commands do nothing; what is typed, its tabs, Escape and
    /// the way back stay.
    pub(in super::super) fn admin_page_refuses(&self, intent: &Intent) -> bool {
        let command = match intent {
            Intent::Admin(action) => {
                // The last ones ask nothing of the server.
                !matches!(
                    action,
                    AdminIntent::ShowTab(_)
                        | AdminIntent::Close
                        | AdminIntent::Fold(_)
                        | AdminIntent::SeeAs(AdminSeeAsIntent::Close)
                        | AdminIntent::Channels(AdminChannelIntent::ShowPane(_))
                        | AdminIntent::Members(
                            AdminMemberIntent::CancelBan
                                | AdminMemberIntent::ClearSearch
                                | AdminMemberIntent::Filter(_)
                        )
                )
            }
            // Files chosen in the window of the system, open before the cut:
            // the list of the imports says what becomes of them.
            Intent::Gifs(GifIntent::Import(_)) => false,
            other => matches!(
                other,
                Intent::Submit(_)
                    | Intent::Gifs(_)
                    | Intent::LinkPreview(_)
                    | Intent::Storage(_)
                    | Intent::ServerTheme(_)
            ),
        };
        command && self.card().is_none() && self.admin_page_waits()
    }

    fn admin_page_mut(&mut self) -> Option<&mut AdminPanel> {
        match self.panel.as_mut() {
            Some(Panel::Admin(panel)) => Some(panel),
            Some(_) | None => None,
        }
    }
}
