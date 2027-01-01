//! The lists of the "Members" tab follow the server (F584): what moves them,
//! what is asked for while the tab is shown, and the answers. The rules are
//! those of [`MemberLists`](crate::app::member_lists::MemberLists).

use std::time::Duration;

use disvoice_protocol::{
    ClientMessage, ErrorCode, MemberEvent, ProfileEvent, RoleEvent, ServerMessage, UserId,
};

use super::super::super::command::{Asked, Command};
use super::super::super::intent::AdminTab;
use super::super::super::panels::Panel;
use super::super::super::panels::admin::{AdminPanel, MembersPanel, ROLE_SELECT, role_select};
use super::super::super::states::ServerStates;
use super::super::AppModel;
use crate::i18n::AdminAction;
use crate::servers::{RequestError, ServerEvent, ServerEventKind, ServerId};

/// "5 minutes ago" gets older: the tab is drawn again at this pace.
const AGES_EVERY: Duration = Duration::from_secs(60);

impl AppModel {
    /// A server event, whatever the tab shown: the lists of its page are
    /// corrected where they are, or are to be read again.
    pub(in super::super) fn members_event(&mut self, event: &ServerEvent) {
        let Some(members) = self.members_of(event.server) else {
            return;
        };
        match &event.kind {
            ServerEventKind::Synchronized => members.lists.connected(),
            ServerEventKind::Message(message) => follow(members, message),
            ServerEventKind::Status(_) | ServerEventKind::Voice(_) => {}
        }
    }

    /// After an action, an event, an answer or a wait: what the tab shown has
    /// to ask for, one request at a time.
    pub(crate) fn settle_member_lists(&mut self, states: &dyn ServerStates) -> Vec<Command> {
        self.close_role_of_gone(states);
        let at = (self.storage.clock.now(), self.storage.clock.date());
        let waits = self.admin_page_waits();
        let Some(panel) = members_tab(self.panel.as_mut()) else {
            return Vec::new();
        };
        let (server, members) = (panel.server, &mut panel.members);
        members.lists.search(members.query());
        if let Some(state) = states.state(server) {
            let gone = |user: UserId| members.is_gone(user, state);
            if members.ban.as_ref().is_some_and(|ban| gone(ban.user)) {
                members.ban = None;
            }
        }
        if waits {
            return Vec::new();
        }
        let revisions = &mut self.revisions;
        let asked = members.lists.next(at, || revisions.next());
        let asked = asked.map(|(ticket, request)| Command::Ask {
            server,
            message: ClientMessage::Members(request),
            asked: Asked::AdminMembers(ticket),
        });
        asked.into_iter().collect()
    }

    /// A page, or its refusal.
    pub(in super::super) fn member_page_arrived(
        &mut self,
        server: ServerId,
        ticket: u64,
        answer: Result<ServerMessage, RequestError>,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let at = (self.storage.clock.now(), self.storage.clock.date());
        if let Some(members) = self.members_of(server) {
            let answer = answer.and_then(|message| match message {
                ServerMessage::Members(event) => Ok(event),
                other => {
                    tracing::warn!("list of members: unexpected answer {other:?}");
                    Err(RequestError::Inconsistent)
                }
            });
            members.lists.answered(ticket, answer, at);
        }
        let mut commands = self.settle_member_lists(states);
        // The name being changed may have lost its row with this page.
        commands.extend(self.settle_gestures(states));
        commands
    }

    /// Time left before the tab shown has something to ask for, or to draw
    /// again.
    pub(crate) fn members_due_in(&self) -> Option<Duration> {
        let (_, members) = self.members_tab_shown()?;
        if self.admin_page_waits() {
            return None;
        }
        let clock = &self.storage.clock;
        let due = members.lists.due_in(clock.now(), clock.date());
        Some(due.map_or(AGES_EVERY, |due| due.min(AGES_EVERY)))
    }

    /// An action refused by `server`; `true` if there is nothing to say: the
    /// ban was already lifted, by someone else or by its end.
    pub(super) fn member_action_failed(
        &mut self,
        server: ServerId,
        action: AdminAction,
        error: &RequestError,
    ) -> bool {
        let lifted =
            action == AdminAction::LiftBan && *error == RequestError::Rejected(ErrorCode::NotFound);
        if lifted && let Some(members) = self.members_of(server) {
            members.lists.moved();
        }
        lifted
    }

    /// Closes the dropdown of the role of a member who has no row any more.
    fn close_role_of_gone(&mut self, states: &dyn ServerStates) {
        let Some((server, members)) = self.members_tab_shown() else {
            return;
        };
        let (Some(open), Some(state)) = (self.select.id(), states.state(server)) else {
            return;
        };
        let online = members.online(state).into_iter().map(|user| user.user_id);
        let offline = members.offline(state).rows.into_iter();
        let mut rows = online.chain(offline.map(|member| member.user_id));
        let of_a_member = open.as_str().starts_with(ROLE_SELECT);
        if of_a_member && !rows.any(|user| role_select(user) == *open) {
            self.select.close();
        }
    }

    /// The "Members" tab, if it is the one shown, and its server.
    pub(in super::super) fn members_tab_shown(&self) -> Option<(ServerId, &MembersPanel)> {
        match &self.panel {
            Some(Panel::Admin(panel)) if panel.tab == AdminTab::Members => {
                Some((panel.server, &panel.members))
            }
            Some(_) | None => None,
        }
    }

    fn members_of(&mut self, server: ServerId) -> Option<&mut MembersPanel> {
        match self.panel.as_mut() {
            Some(Panel::Admin(panel)) if panel.server == server => Some(&mut panel.members),
            Some(_) | None => None,
        }
    }
}

fn members_tab(panel: Option<&mut Panel>) -> Option<&mut AdminPanel> {
    match panel {
        Some(Panel::Admin(panel)) if panel.tab == AdminTab::Members => Some(panel),
        Some(_) | None => None,
    }
}

/// What a message changes in the lists: a nickname, a picture and roles where
/// they are; arrivals, departures and bans by reading them again.
fn follow(members: &mut MembersPanel, message: &ServerMessage) {
    let moved = matches!(
        message,
        ServerMessage::UserConnected { .. }
            | ServerMessage::UserDisconnected { .. }
            | ServerMessage::Members(MemberEvent::MembersChanged)
    );
    if moved {
        members.lists.moved();
    }
    if let ServerMessage::Roles(RoleEvent::MemberRolesChanged { members: ranked }) = message {
        for member in ranked.as_slice() {
            members.lists.ranked(member.user_id, &member.standing);
        }
    }
    let ServerMessage::Profile(event) = message else {
        return;
    };
    match event {
        ProfileEvent::NicknameChanged { user_id, nickname } => {
            members.lists.renamed(*user_id, nickname);
            // They may answer the search now, or no longer.
            if members.query().is_some() {
                members.lists.moved();
            }
        }
        ProfileEvent::AvatarChanged { user_id, avatar } => {
            members.lists.pictured(*user_id, avatar.as_ref());
        }
        ProfileEvent::MemberCountChanged { .. } => members.lists.moved(),
        ProfileEvent::StatusChanged { .. }
        | ProfileEvent::ProfileChanged { .. }
        | ProfileEvent::ProfileModerated { .. }
        | ProfileEvent::Profile { .. }
        | ProfileEvent::ProfileFeaturesChanged { .. } => {}
    }
}
