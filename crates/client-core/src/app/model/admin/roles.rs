//! "Roles" tab of the administration (F592 to F595): its creation line, the
//! order of the roles, changed by a drag or by the arrows of the keyboard, and
//! the settings of one of them, translated into requests. The server judges
//! them all; why it refuses is said in the words of the roles.

use disvoice_protocol::{
    ClientMessage, ErrorCode, MAX_ROLES, Position, RightState, RoleId, RoleName, RoleRequest,
    ServerRight,
};

use super::moves::without_moved;
use super::{AppModel, Form};
use crate::app::command::{Command, Purpose};
use crate::app::intent::{AdminRoleIntent, Arrow, RoleSpot};
use crate::app::palette::NamedColor;
use crate::app::panels::Panel;
use crate::app::panels::admin::{AdminPanel, RolesPanel};
use crate::app::states::ServerStates;
use crate::app::time::TimeZoneChoice;
use crate::i18n::{AdminAction, AdminText, ConnectionText, RolesLabel, Translated};
use crate::servers::{RequestError, ServerId};
use crate::state::ServerState;
use crate::state::roles::Nature;

/// The roles the admins created, the highest first: the only ones that move.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RoleOrder(Vec<RoleId>);

impl RoleOrder {
    pub(crate) fn new(created: impl Iterator<Item = RoleId>) -> Self {
        Self(created.collect())
    }

    fn of(state: &ServerState) -> Self {
        Self::new(state.roles().of(Nature::Created).map(|role| role.id))
    }

    fn rank(&self, id: RoleId) -> Option<usize> {
        self.0.iter().position(|known| *known == id)
    }

    /// Rank of `moved` let go at `spot`, itself not counted, as the server
    /// reads a [`Position`]; `None` if it stays where it is, or if either is
    /// gone.
    pub(crate) fn dropped(&self, moved: RoleId, spot: RoleSpot) -> Option<usize> {
        let from = self.rank(moved)?;
        let to = match spot {
            RoleSpot::First => 0,
            RoleSpot::Before(onto) => self.rank(onto)?,
            RoleSpot::After(onto) => self.rank(onto)? + 1,
            RoleSpot::Last => self.0.len(),
        };
        without_moved(from, to)
    }

    /// Where one press of an arrow takes it; `None` at the end of the list.
    fn pushed(&self, moved: RoleId, arrow: Arrow) -> Option<usize> {
        let from = self.rank(moved)?;
        match arrow {
            Arrow::Up => from.checked_sub(1),
            Arrow::Down => Some(from + 1).filter(|to| *to < self.0.len()),
        }
    }
}

/// A request on the roles and its name, to explain a refusal.
type Asked = (RoleRequest, AdminAction);

/// An action of the tab: what it sends, if anything.
pub(super) fn act(
    form: Form<'_>,
    action: AdminRoleIntent,
    state: &ServerState,
) -> Option<super::Request> {
    let tab = &mut form.panel.roles;
    let asked = match action {
        AdminRoleIntent::SetNewColor(color) => {
            tab.new_color = color;
            None
        }
        AdminRoleIntent::SetNewParent(parent) => {
            tab.new_parent = Some(parent);
            None
        }
        AdminRoleIntent::Create => create(form, state),
        AdminRoleIntent::OpenSettings(role) => {
            tab.settings = state.roles().get(role).map(|role| role.id);
            None
        }
        AdminRoleIntent::CloseSettings => {
            tab.settings = None;
            None
        }
        AdminRoleIntent::Lift => None,
        AdminRoleIntent::Drop(moved, spot) => {
            let order = RoleOrder::of(state);
            let rank = order.dropped(moved, spot);
            goes(tab, order, moved, rank)
        }
        AdminRoleIntent::Push(moved, arrow) => push(tab, state, moved, arrow),
        AdminRoleIntent::Delete(role) => Some(delete(role)),
        AdminRoleIntent::SetColor(role, color) => Some(set_color(role, color)),
        AdminRoleIntent::SetParent(role, parent) => Some(set_parent(role, parent)),
        AdminRoleIntent::SetRight(role, right, given) => Some(set_right(role, right, given)),
    };
    asked.map(|(request, action)| (ClientMessage::Roles(request), action))
}

fn delete(role_id: RoleId) -> Asked {
    let request = RoleRequest::DeleteRole {
        role_id,
        confirmed: None,
    };
    (request, AdminAction::DeleteRole)
}

fn set_color(role_id: RoleId, color: NamedColor) -> Asked {
    let color = color.into();
    let request = RoleRequest::SetRoleColor { role_id, color };
    (request, AdminAction::RoleColor)
}

fn set_parent(role_id: RoleId, parent_id: RoleId) -> Asked {
    let request = RoleRequest::SetRoleParent {
        role_id,
        parent_id,
        confirmed: None,
    };
    (request, AdminAction::RoleParent)
}

fn set_right(role_id: RoleId, right: ServerRight, state: RightState) -> Asked {
    let request = RoleRequest::SetRoleRight {
        role_id,
        right,
        state,
    };
    (request, AdminAction::RoleRight)
}

/// The role to create has too the rights of the one chosen, of everybody's if
/// that one is gone.
pub(crate) fn new_parent(tab: &RolesPanel, state: &ServerState) -> Option<RoleId> {
    let roles = state.roles();
    let chosen = tab.new_parent.filter(|id| roles.get(*id).is_some());
    chosen.or_else(|| roles.of(Nature::Everyone).next().map(|role| role.id))
}

fn create(form: Form<'_>, state: &ServerState) -> Option<Asked> {
    let panel = form.panel;
    let Ok(name) = RoleName::new(panel.roles.new_name.text().trim()) else {
        let rule = |lang| RolesLabel::NameRule.text(lang).to_owned();
        panel.error = Some(Translated::new(rule));
        return None;
    };
    // Known here already: the name stays, to be corrected.
    if let Some(why) = not_creatable(&name, state) {
        panel.error = Some(Translated::new(|lang| {
            let reason = why.text(lang).to_owned();
            let action = AdminAction::CreateRole;
            AdminText::Failed { action, reason }.text(lang)
        }));
        return None;
    }
    let parent_id = new_parent(&panel.roles, state)?;
    panel.roles.new_name.write("", form.revisions);
    let request = RoleRequest::CreateRole {
        name,
        color: panel.roles.new_color.into(),
        parent_id,
    };
    Some((request, AdminAction::CreateRole))
}

/// Why the server would refuse a role of this name.
fn not_creatable(name: &RoleName, state: &ServerState) -> Option<RolesLabel> {
    let roles = state.roles().all();
    if roles.iter().any(|role| role.name.key() == name.key()) {
        Some(RolesLabel::NameTaken)
    } else {
        (roles.len() >= MAX_ROLES).then_some(RolesLabel::TooMany)
    }
}

/// What an arrow on a handle sends; nothing before the answer to the move
/// before: a key held goes at the pace of the server.
fn push(tab: &mut RolesPanel, state: &ServerState, moved: RoleId, arrow: Arrow) -> Option<Asked> {
    let order = RoleOrder::of(state);
    if tab.moving.as_ref() == Some(&order) {
        return None;
    }
    let rank = order.pushed(moved, arrow);
    goes(tab, order, moved, rank)
}

/// The role `role_id` goes to this rank of `order`, if it moves.
fn goes(
    tab: &mut RolesPanel,
    order: RoleOrder,
    role_id: RoleId,
    rank: Option<usize>,
) -> Option<Asked> {
    let position = Position(u32::try_from(rank?).ok()?);
    tab.moving = Some(order);
    let request = RoleRequest::MoveRole { role_id, position };
    Some((request, AdminAction::MoveRole))
}

/// Why the server refused, in the words of the roles where it has a code for
/// several reasons.
pub(in super::super) fn refusal(
    action: AdminAction,
    error: &RequestError,
    zone: TimeZoneChoice,
) -> Translated {
    let named = matches!(action, AdminAction::CreateRole | AdminAction::RenameRole);
    let known = match error {
        RequestError::Rejected(ErrorCode::InvalidState) if named => Some(RolesLabel::NameTaken),
        RequestError::Rejected(ErrorCode::RoleCycle) => Some(RolesLabel::Cycle),
        _ => None,
    };
    Translated::new(|lang| match known {
        Some(label) => label.text(lang).to_owned(),
        None => ConnectionText::Request(error.clone(), zone).text(lang),
    })
}

impl AppModel {
    /// A role was not created: the server has the same code for a name taken
    /// and for too many roles, which the list tells apart.
    pub(in super::super) fn role_not_created(
        &mut self,
        server: ServerId,
        error: &RequestError,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let full = states
            .state(server)
            .is_some_and(|state| state.roles().all().len() >= MAX_ROLES);
        let action = AdminAction::CreateRole;
        if full && *error == RequestError::Rejected(ErrorCode::InvalidState) {
            let reason = Translated::new(|lang| RolesLabel::TooMany.text(lang).to_owned());
            self.say_refusal(server, action, &reason);
            return Vec::new();
        }
        self.request_failed(server, Purpose::Admin(action), error);
        Vec::new()
    }

    /// After an event: the settings of a role that is gone empty, with its
    /// dropdown, and the arrows start again from a new order.
    pub(super) fn settle_roles(&mut self, state: &ServerState) {
        let Some(Panel::Admin(panel)) = self.panel.as_mut() else {
            return;
        };
        let AdminPanel { roles: tab, .. } = &mut **panel;
        tab.moving.take_if(|order| *order != RoleOrder::of(state));
        let gone = |id: &mut RoleId| state.roles().get(*id).is_none();
        if tab.settings.take_if(gone).is_some() {
            self.select.close();
        }
    }
}
