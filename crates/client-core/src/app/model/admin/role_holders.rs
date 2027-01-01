//! Who has the role whose settings are open (F592): the offline ones are read
//! from the server, whatever the "Members" tab read. The rules are those of
//! [`RoleHolders`].

use std::time::Duration;

use disvoice_protocol::{
    ClientMessage, MemberEvent, MemberFilter, ProfileEvent, RoleEvent, ServerMessage,
};

use super::super::super::command::{Asked, Command};
use super::super::super::member_lists::holders::RoleHolders;
use super::super::super::panels::Panel;
use super::super::super::panels::admin::AdminPanel;
use super::super::super::states::ServerStates;
use super::super::AppModel;
use crate::servers::{RequestError, ServerEvent, ServerEventKind, ServerId};
use crate::state::ServerState;
use crate::state::roles::{Nature, nature};

/// The offline members to read for the role whose settings are open; nobody
/// for everybody's role.
fn wanted(panel: &AdminPanel, state: &ServerState) -> Option<MemberFilter> {
    let role = state.roles().get(panel.roles.settings?)?;
    match nature(role) {
        Nature::Everyone => None,
        // Nobody was given that one.
        Nature::Visitor => Some(MemberFilter::Visitors),
        Nature::Admin | Nature::Created => Some(MemberFilter::Role { role_id: role.id }),
    }
}

impl AppModel {
    /// After an action, an event, an answer or a wait: what the settings of the
    /// role shown have to ask for, one request at a time.
    pub(super) fn settle_role_holders(&mut self, states: &dyn ServerStates) -> Vec<Command> {
        let now = self.storage.clock.now();
        let waits = self.admin_page_waits();
        let Some(Panel::Admin(panel)) = self.panel.as_mut() else {
            return Vec::new();
        };
        let server = panel.server;
        if let Some(state) = states.state(server) {
            let filter = wanted(panel, state);
            let holders = &mut panel.roles.holders;
            if holders.as_ref().map(RoleHolders::filter) != filter {
                *holders = filter.map(RoleHolders::new);
            }
        }
        let Some(holders) = panel.roles.holders.as_mut().filter(|_| !waits) else {
            return Vec::new();
        };
        let revisions = &mut self.revisions;
        let asked = holders.next(now, || revisions.next());
        let asked = asked.map(|(ticket, request)| Command::Ask {
            server,
            message: ClientMessage::Members(request),
            asked: Asked::RoleHolders(ticket),
        });
        asked.into_iter().collect()
    }

    /// A page of them, or its refusal.
    pub(in super::super) fn role_holders_arrived(
        &mut self,
        server: ServerId,
        ticket: u64,
        answer: Result<ServerMessage, RequestError>,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let now = self.storage.clock.now();
        if let Some(holders) = self.holders_of(server) {
            let answer = answer.and_then(|message| match message {
                ServerMessage::Members(event) => Ok(event),
                other => {
                    tracing::warn!("holders of a role: unexpected answer {other:?}");
                    Err(RequestError::Inconsistent)
                }
            });
            holders.answered(ticket, answer, now);
        }
        self.settle_role_holders(states)
    }

    /// Time left before the next page of them.
    pub(super) fn role_holders_due_in(&self) -> Option<Duration> {
        let Some(Panel::Admin(panel)) = &self.panel else {
            return None;
        };
        let holders = panel.roles.holders.as_ref()?;
        holders.due_in(self.storage.clock.now())
    }

    /// What a server event changes among them.
    pub(in super::super) fn role_holders_event(&mut self, event: &ServerEvent) {
        let Some(holders) = self.holders_of(event.server) else {
            return;
        };
        match &event.kind {
            ServerEventKind::Synchronized => holders.connected(),
            ServerEventKind::Message(message) => follow(holders, message),
            ServerEventKind::Status(_) | ServerEventKind::Voice(_) => {}
        }
    }

    fn holders_of(&mut self, server: ServerId) -> Option<&mut RoleHolders> {
        match self.panel.as_mut() {
            Some(Panel::Admin(panel)) if panel.server == server => panel.roles.holders.as_mut(),
            Some(_) | None => None,
        }
    }
}

/// Who is gone, other roles, another name: nothing else says who has a role.
fn follow(holders: &mut RoleHolders, message: &ServerMessage) {
    if let ServerMessage::UserDisconnected { .. }
    | ServerMessage::Members(MemberEvent::MembersChanged) = message
    {
        holders.moved();
    }
    if let ServerMessage::Roles(RoleEvent::MemberRolesChanged { members }) = message {
        for member in members.as_slice() {
            holders.ranked(member.user_id, &member.standing);
        }
    }
    if let ServerMessage::Profile(ProfileEvent::NicknameChanged { user_id, nickname }) = message {
        holders.renamed(*user_id, nickname);
    }
}
