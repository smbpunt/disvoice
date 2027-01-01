//! "Roles" tab of the administration on screen (F592 to F595, F615): the
//! creation line, the roles in the order the admins chose, and the settings of
//! the one whose gear was pressed.

use disvoice_protocol::{AccessSubject, OfflineMember, RightState, RoleId, RoleInfo, ServerRight};

use super::super::super::arming::ArmTarget;
use super::super::super::inline_edit::EditTarget;
use super::super::super::intent::{
    AdminIntent, AdminRoleIntent, AdminSeeAsIntent, Intent, RoleSpot, SelectId,
};
use super::super::super::member_lists::holders::{Reading, RoleHolders};
use super::super::super::model::AppModel;
use super::super::super::model::admin::roles::{RoleOrder, new_parent};
use super::super::super::palette::NamedColor;
use super::super::super::panels::admin::AdminPanel;
use super::super::{ActionView, ConfirmView, FieldView, NameView, SelectView, field_view};
use super::parts::{CheckRowView, CheckState};
use super::see_as::eye;
use crate::i18n::{AdminLabel, GestureLabel, Lang, RolesLabel, RolesText};
use crate::state::ServerState;
use crate::state::roles::{Nature, Roles, Source, nature};

/// A role of the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdminRoleView {
    /// Role.
    pub id: RoleId,
    /// Name and pencil.
    pub name: NameView,
    /// Colour.
    pub color: NamedColor,
    /// Whose rights it has too; for a built-in one, who has it.
    pub under: String,
    /// Its settings are open.
    pub open: bool,
    /// « Voir comme » this role (F610).
    pub see_as: Option<ActionView>,
    /// Trash; `None` for a built-in one.
    pub delete: Option<ConfirmView>,
}

/// "Roles" tab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdminRolesView {
    /// Name of a new role.
    pub new_name: FieldView,
    /// Its colour.
    pub new_color: NamedColor,
    /// The choice of this colour, by its name.
    pub new_colors: SelectView,
    /// Role whose rights it will have too.
    pub new_parent: SelectView,
    /// Stay at the top: the admins.
    pub top: Vec<AdminRoleView>,
    /// Those the admins created, which move.
    pub created: Vec<AdminRoleView>,
    /// Stay at the bottom: the visitors, then everybody.
    pub bottom: Vec<AdminRoleView>,
    /// Settings of a role, once its gear was pressed.
    pub settings: Option<RoleSettingsView>,
}

impl AdminRolesView {
    /// Would `moved`, let go at `spot`, change place (F595)?
    pub fn moves(&self, moved: RoleId, spot: RoleSpot) -> bool {
        let order = RoleOrder::new(self.created.iter().map(|role| role.id));
        order.dropped(moved, spot).is_some()
    }
}

/// Settings of a role, each applied at once.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoleSettingsView {
    /// Role.
    pub id: RoleId,
    /// Its name.
    pub name: String,
    /// The line under its name in the list.
    pub under: String,
    /// Its colour.
    pub color: NamedColor,
    /// Role whose rights it has too; `None` for a built-in one.
    pub parent: Option<SelectView>,
    /// Its rights on the server.
    pub rights: RoleRightsView,
    /// Who has it.
    pub holders: RoleHoldersView,
}

impl RoleSettingsView {
    /// What choosing this colour sends.
    pub fn pick(&self, color: NamedColor) -> Intent {
        act(AdminRoleIntent::SetColor(self.id, color))
    }
}

/// Rights of a role on the server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RoleRightsView {
    /// A box for each.
    Boxes(Vec<CheckRowView>),
    /// Nothing to tick, and why.
    Fixed(String),
}

/// Those who have a role.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoleHoldersView {
    /// Their nicknames: those connected, then the others.
    pub names: Vec<String>,
    /// In place of the names, or what they lack for now.
    pub note: Option<String>,
}

fn act(action: AdminRoleIntent) -> Intent {
    Intent::Admin(AdminIntent::Roles(action))
}

/// What every row and the settings are made from.
struct Tab<'a> {
    model: &'a AppModel,
    panel: &'a AdminPanel,
    state: &'a ServerState,
    roles: Roles<'a>,
    lang: Lang,
}

pub(super) fn tab(model: &AppModel, panel: &AdminPanel, state: &ServerState) -> AdminRolesView {
    let roles = state.roles();
    let tab = Tab {
        model,
        panel,
        state,
        roles,
        lang: model.lang(),
    };
    let open = panel.roles.settings.and_then(|id| roles.get(id));
    let visitors = roles.of(Nature::Visitor);
    let bottom = visitors.chain(roles.of(Nature::Everyone));
    AdminRolesView {
        new_name: field_view(&panel.roles.new_name),
        new_color: panel.roles.new_color,
        new_colors: tab.new_colors(),
        new_parent: tab.parent_of_new(),
        top: roles.of(Nature::Admin).map(|role| tab.row(role)).collect(),
        created: roles
            .of(Nature::Created)
            .map(|role| tab.row(role))
            .collect(),
        bottom: bottom.map(|role| tab.row(role)).collect(),
        settings: open.map(|role| tab.settings(role)),
    }
}

impl Tab<'_> {
    fn label(&self, label: RolesLabel) -> String {
        label.text(self.lang).to_owned()
    }

    fn new_colors(&self) -> SelectView {
        self.model.select(
            SelectId::new("new-role-color"),
            RolesLabel::Color.text(self.lang),
            &self.panel.roles.new_color,
            NamedColor::ALL,
            |color| color.name(self.lang).to_owned(),
            |color| act(AdminRoleIntent::SetNewColor(color)),
        )
    }

    fn parent_of_new(&self) -> SelectView {
        let chosen = new_parent(&self.panel.roles, self.state);
        let send = AdminRoleIntent::SetNewParent;
        self.parents(SelectId::new("new-role-parent"), None, chosen, send)
    }

    /// The choice of a parent for `child`, or for a role to create.
    fn parents(
        &self,
        id: SelectId,
        child: Option<RoleId>,
        chosen: Option<RoleId>,
        send: impl Fn(RoleId) -> AdminRoleIntent,
    ) -> SelectView {
        let name = |id: Option<RoleId>| id.and_then(|id| self.roles.get(id));
        let offered = self.roles.parents_for(child);
        // Everything offered is a role: only the current one may be missing.
        self.model.select(
            id,
            RolesLabel::Parent.text(self.lang),
            &chosen,
            offered.map(|role| Some(role.id)),
            |id| name(*id).map_or_else(String::new, |role| role.name.to_string()),
            |id| id.map_or(act(AdminRoleIntent::Lift), |id| act(send(id))),
        )
    }

    fn row(&self, role: &RoleInfo) -> AdminRoleView {
        let server = self.panel.server;
        let hint = AdminLabel::RenameHint.text(self.lang).to_owned();
        let target = EditTarget::Role(server, role.id);
        let created = nature(role) == Nature::Created;
        AdminRoleView {
            id: role.id,
            name: self
                .model
                .name_view(role.name.to_string(), target, Some(hint)),
            color: role.color.into(),
            under: self.under(role),
            open: self.panel.roles.settings == Some(role.id),
            see_as: eye(
                self.state,
                AdminSeeAsIntent::Subject(AccessSubject::Role { role_id: role.id }),
                self.lang,
            ),
            delete: created.then(|| {
                let question = GestureLabel::DeleteQuestion.text(self.lang);
                let hint = RolesLabel::DeleteHint.text(self.lang);
                let target = ArmTarget::Role(server, role.id);
                self.model.confirm_view(target, ("", question, hint))
            }),
        }
    }

    fn under(&self, role: &RoleInfo) -> String {
        match nature(role) {
            Nature::Admin => self.label(RolesLabel::AdminLine),
            Nature::Visitor => self.label(RolesLabel::VisitorLine),
            Nature::Everyone => self.label(RolesLabel::EveryoneLine),
            Nature::Created => match self.roles.parent(role.id) {
                Some(parent) => RolesText::AlsoRightsOf(parent.name.to_string()).text(self.lang),
                None => String::new(),
            },
        }
    }

    fn settings(&self, role: &RoleInfo) -> RoleSettingsView {
        let parent = (nature(role) == Nature::Created).then(|| {
            let id = SelectId::new(format!("role-parent-{}", role.id));
            let chosen = self.roles.parent(role.id).map(|parent| parent.id);
            let send = |parent| AdminRoleIntent::SetParent(role.id, parent);
            self.parents(id, Some(role.id), chosen, send)
        });
        RoleSettingsView {
            id: role.id,
            name: role.name.to_string(),
            under: self.under(role),
            color: role.color.into(),
            parent,
            rights: self.rights(role),
            holders: self.holders(role),
        }
    }

    fn rights(&self, role: &RoleInfo) -> RoleRightsView {
        match nature(role) {
            Nature::Admin => RoleRightsView::Fixed(self.label(RolesLabel::AdminRights)),
            Nature::Visitor => {
                let everyone = self.roles.of(Nature::Everyone).next();
                let name = everyone.map_or_else(String::new, |role| role.name.to_string());
                RoleRightsView::Fixed(RolesText::VisitorRights(name).text(self.lang))
            }
            Nature::Created | Nature::Everyone => {
                let rows = ServerRight::ALL.map(|right| self.right(role.id, right));
                RoleRightsView::Boxes(rows.into())
            }
        }
    }

    fn right(&self, id: RoleId, right: ServerRight) -> CheckRowView {
        let set = |state| act(AdminRoleIntent::SetRight(id, right, state));
        CheckRowView {
            label: self.label(RolesLabel::Right(right)),
            color: None,
            state: match self.roles.source(id, right) {
                Source::None => CheckState::Off(set(RightState::Given)),
                Source::Own => CheckState::On(set(RightState::NotGiven)),
                Source::From(parent) => {
                    CheckState::Held(RolesText::From(parent.name.to_string()).text(self.lang))
                }
            },
        }
    }

    /// Those connected, then the others, as far as they are read.
    fn holders(&self, role: &RoleInfo) -> RoleHoldersView {
        if nature(role) == Nature::Everyone {
            return RoleHoldersView {
                names: Vec::new(),
                note: Some(self.label(RolesLabel::Everybody)),
            };
        }
        let online = self.state.column().into_iter();
        let online = online.map(|user| (&user.nickname, &user.standing));
        let read = self.panel.roles.holders.as_ref();
        let offline = read.map_or(&[][..], RoleHolders::rows);
        let gone = |member: &&OfflineMember| self.state.online_user(member.user_id).is_none();
        let offline = offline.iter().filter(gone);
        let offline = offline.map(|member| (&member.nickname, &member.standing));
        let names: Vec<String> = online
            .chain(offline)
            .filter(|(_, standing)| standing.roles.as_slice().contains(&role.id))
            .map(|(nickname, _)| nickname.to_string())
            .collect();
        let note = match read.map_or(Reading::Running, RoleHolders::reading) {
            Reading::Running => Some(RolesLabel::HoldersRead),
            Reading::Failed => Some(RolesLabel::HoldersFailed),
            Reading::Whole if names.is_empty() => Some(RolesLabel::Nobody),
            Reading::Whole => None,
        };
        RoleHoldersView {
            names,
            note: note.map(|label| self.label(label)),
        }
    }
}
