//! The lists of the "Members" tab follow the server (F584): what moves them,
//! what is asked for while the tab is shown, and the answers. The rules are
//! those of [`MemberLists`](crate::app::member_lists::MemberLists).

use std::time::Duration;

use disvoice_protocol::{
    ClientMessage, ErrorCode, MemberEvent, ProfileEvent, RoleEvent, ServerMessage, Standing, UserId,
};

use super::super::super::command::{Asked, Command};
use super::super::super::intent::AdminTab;
use super::super::super::member_lists::BanAccess;
use super::super::super::panels::Panel;
use super::super::super::panels::admin::{
    AdminPanel, MembersPanel, ROLE_SELECT, give_role, role_select,
};
use super::super::super::states::ServerStates;
use super::super::AppModel;
use crate::i18n::AdminAction;
use crate::servers::{RequestError, ServerEvent, ServerEventKind, ServerId};
use crate::state::ServerState;
use crate::state::rights::{MemberGesture, ServerRight};

/// "5 minutes ago" gets older: the tab is drawn again at this pace.
const AGES_EVERY: Duration = Duration::from_secs(60);

impl AppModel {
    /// A server event, whatever the tab shown: the lists of its page are
    /// corrected where they are, or are to be read again.
    pub(in super::super) fn members_event(
        &mut self,
        event: &ServerEvent,
        states: &dyn ServerStates,
    ) {
        let Some(members) = self.members_of(event.server) else {
            return;
        };
        match &event.kind {
            ServerEventKind::Synchronized => members.lists.connected(),
            ServerEventKind::Message(message) => {
                if let Some(state) = states.state(event.server) {
                    follow(members, message, state);
                }
            }
            ServerEventKind::Status(_) | ServerEventKind::Voice(_) => {}
        }
    }

    /// After an action, an event, an answer or a wait: what the "Members" tab,
    /// the settings of a role, « Voir comme » or the settings of a channel have to
    /// ask for.
    pub(crate) fn settle_member_lists(&mut self, states: &dyn ServerStates) -> Vec<Command> {
        let mut commands = self.settle_members_tab(states);
        commands.extend(self.settle_role_holders(states));
        commands.extend(self.settle_see_as());
        commands.extend(self.settle_scope_settings());
        commands
    }

    /// What the tab shown has to ask for, one request at a time.
    fn settle_members_tab(&mut self, states: &dyn ServerStates) -> Vec<Command> {
        self.close_roles_changed(states);
        let at = (self.storage.clock.now(), self.storage.clock.date());
        let waits = self.admin_page_waits();
        let Some(panel) = members_tab(self.panel.as_mut()) else {
            return Vec::new();
        };
        let (server, members) = (panel.server, &mut panel.members);
        members.lists.search(members.query());
        if let Some(state) = states.state(server) {
            // The bans are for whoever manages the members (F584).
            members
                .lists
                .reads_bans(match state.may(ServerRight::ManageMembers) {
                    true => BanAccess::Given,
                    false => BanAccess::Refused,
                });
            let lost = |user: UserId| {
                members.is_unseen(user, state) || !members.allows(user, MemberGesture::Ban, state)
            };
            if members.ban.as_ref().is_some_and(|ban| lost(ban.user)) {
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
        if self.admin_page_waits() {
            return None;
        }
        let waits = [
            self.members_tab_due_in(),
            self.role_holders_due_in(),
            self.see_as_due_in(),
            self.scope_settings_due_in(),
        ];
        waits.into_iter().flatten().min()
    }

    fn members_tab_due_in(&self) -> Option<Duration> {
        let (_, members) = self.members_tab_shown()?;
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

    /// Closes the roles offered to a member who has no row any more, or to whom
    /// others can be given now: Enter would act on what is not on screen.
    fn close_roles_changed(&mut self, states: &dyn ServerStates) {
        let Some((server, members)) = self.members_tab_shown() else {
            return;
        };
        let (Some(open), Some(state)) = (self.select.id(), states.state(server)) else {
            return;
        };
        if !open.as_str().starts_with(ROLE_SELECT) {
            return;
        }
        let online = members.online(state).into_iter();
        let online = online.map(|user| (user.user_id, &user.standing));
        let offline = members.offline(state).rows.into_iter();
        let offline = offline.map(|member| (member.user_id, &member.standing));
        let mut rows = online.chain(offline);
        let offered = rows.any(|(user, standing)| {
            let roles = state.roles_to_give(user, standing);
            let choices: Vec<_> = roles.map(|role| Some(give_role(user, role.id))).collect();
            let id = role_select(user);
            id == *open && self.select.highlighted(&id, &choices).is_some()
        });
        if !offered {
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
fn follow(members: &mut MembersPanel, message: &ServerMessage, state: &ServerState) {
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
            let visitor = |standing: &Standing| state.roles().is_visitor(standing);
            members
                .lists
                .ranked(member.user_id, &member.standing, visitor);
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
