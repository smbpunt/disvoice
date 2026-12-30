//! The gestures of a member's row in the "Members" tab (F585): their
//! nickname, by its pencil, and what kicks them. The nickname of a member is
//! one name, on their card or on their row.

use super::super::super::intent::{AdminTab, CardTarget};
use super::super::super::panels::Panel;
use super::super::super::panels::admin::MembersPanel;
use super::super::super::states::ServerStates;
use super::super::{AppModel, Slot};
use super::Row;
use crate::servers::ServerId;
use disvoice_protocol::UserId;

impl AppModel {
    /// The nickname that the open card, or the row, of `member` lets me
    /// change.
    pub(super) fn nickname_to_change(
        &self,
        member: CardTarget,
        states: &dyn ServerStates,
    ) -> Option<String> {
        self.card_nickname(member, states).or_else(|| {
            let members = self.members_in_front(member.server)?;
            if self.admin_page_waits() {
                return None;
            }
            members.nickname_of(member.user, states.state(member.server)?)
        })
    }

    /// Where the nickname of `member` stands, on the card or on the row its
    /// field was opened: closing the card leaves its field. A row that changes
    /// group is still there while the lists are read; without one any more,
    /// what was half typed is not sent.
    pub(super) fn nickname_row(&self, member: CardTarget, states: &dyn ServerStates) -> Row {
        if self.gestures.on_card {
            return match self.card_is_of(member) {
                true => Row::Shown,
                false => Row::Hidden,
            };
        }
        let Some(members) = self.members_in_front(member.server) else {
            return Row::Hidden;
        };
        let state = states.state(member.server);
        if state.is_some_and(|state| members.is_gone(member.user, state)) {
            Row::Gone
        } else {
            Row::Shown
        }
    }

    /// Is the page over the server away? What is typed on a row then waits in
    /// its field (F579).
    pub(super) fn row_waits(&self, server: ServerId) -> bool {
        !self.gestures.on_card
            && self.members_in_front(server).is_some()
            && !self.slot(server).is_some_and(Slot::is_online)
    }

    /// A nickname was changed: a member offline, or invisible, may only show
    /// it by a reading, and the search may answer otherwise.
    pub(super) fn members_renamed(&mut self, server: ServerId) {
        if let Some(Panel::Admin(panel)) = self.panel.as_mut()
            && panel.server == server
        {
            panel.members.lists.moved();
        }
    }

    /// May this member be kicked from their row now? Only someone I see
    /// connected, an invisible one in voice included (F286).
    pub(super) fn member_to_kick(
        &self,
        server: ServerId,
        user: UserId,
        states: &dyn ServerStates,
    ) -> bool {
        let (Some(members), Some(state)) = (self.members_in_front(server), states.state(server))
        else {
            return false;
        };
        let mut online = members.online(state).into_iter();
        !self.admin_page_waits()
            && user != state.user_id()
            && online.any(|known| known.user_id == user)
    }

    /// The "Members" tab of `server`, on screen with nothing over it.
    fn members_in_front(&self, server: ServerId) -> Option<&MembersPanel> {
        match &self.panel {
            Some(Panel::Admin(panel)) if self.admin_tab_in_front(server, AdminTab::Members) => {
                Some(&panel.members)
            }
            Some(_) | None => None,
        }
    }
}
