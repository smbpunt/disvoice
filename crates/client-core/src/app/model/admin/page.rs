//! The administration as a page (F575, F579): its tabs and what each asks the
//! server for, its closing when I may no longer be there, and its wait while
//! the server is away.

use super::super::super::command::Command;
use super::super::super::intent::{AdminIntent, AdminMemberIntent, AdminTab, GifIntent, Intent};
use super::super::super::panels::Panel;
use super::super::super::panels::admin::AdminPanel;
use super::super::super::states::ServerStates;
use super::super::{AppModel, Slot, storage};
use super::moves::ChannelOrder;
use crate::servers::{ConnectionStatus, ServerId};
use crate::state::rights::ServerRight;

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
        panel.leave_tab();
        panel.tab = tab;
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

    /// Connected again with the page open: the tab shown is read again.
    pub(in super::super) fn admin_page_after_cut(
        &mut self,
        server: ServerId,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let shown = self
            .admin_page_mut()
            .is_some_and(|panel| panel.server == server);
        if shown && administers(server, states) {
            self.gifs_after_cut(server);
            self.read_admin_tab(states)
        } else {
            Vec::new()
        }
    }

    /// After an event: the page closes once I am no longer an admin of its
    /// server, or once its link has stopped, kicked and banned included. A
    /// server only away keeps it. A name being typed on it then goes with it:
    /// nothing is sent nor said, so that the banner keeps telling why.
    pub(in super::super) fn settle_admin_page(&mut self, states: &dyn ServerStates) {
        let Some(server) = self.admin_page_mut().map(|panel| panel.server) else {
            return;
        };
        let stopped = self
            .slot(server)
            .is_none_or(|slot| matches!(slot.status, ConnectionStatus::Stopped(_)));
        if stopped || !administers(server, states) {
            self.gestures.edit = None;
            self.close_panel();
            return;
        }
        if let (Some(panel), Some(state)) = (self.admin_page_mut(), states.state(server))
            && panel.channels.moving.as_ref() != Some(&ChannelOrder::of(state))
        {
            panel.channels.moving = None;
        }
        if let Some(state) = states.state(server) {
            self.settle_roles(state);
        }
        // The settings of a channel that is gone empty (F583).
        let open = |panel: &AdminPanel| panel.channels.settings;
        if let (Some(panel), Some(state)) = (self.admin_page_mut(), states.state(server))
            && open(panel).is_some_and(|channel| state.channel(channel).is_none())
        {
            panel.show_settings(None);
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
                // The last three ask nothing of the server.
                !matches!(
                    action,
                    AdminIntent::ShowTab(_)
                        | AdminIntent::Close
                        | AdminIntent::Fold(_)
                        | AdminIntent::Members(
                            AdminMemberIntent::CancelBan | AdminMemberIntent::ClearSearch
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

/// May I administer `server`, as it last said?
fn administers(server: ServerId, states: &dyn ServerStates) -> bool {
    let state = states.state(server);
    state.is_some_and(|state| state.may(ServerRight::Administer))
}
