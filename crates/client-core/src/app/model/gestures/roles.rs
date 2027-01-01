//! The name of a role, changed by its pencil, and its trash (F592, F593), in
//! the "Roles" tab.

use disvoice_protocol::{ClientMessage, RoleId, RoleName, RoleRequest};

use super::super::super::command::{Command, Purpose};
use super::super::super::inline_edit::{EditTarget, Judged};
use super::super::super::intent::AdminTab;
use super::super::super::states::ServerStates;
use super::super::admin::roles::refusal;
use super::super::{AppModel, Slot};
use crate::i18n::{AdminAction, AdminText, Notice, RolesLabel, Translated};
use crate::servers::{RequestError, ServerId};
use crate::state::roles::{Nature, nature};

impl AppModel {
    /// The name of a role, where it may be changed: a built-in one too.
    pub(super) fn role_to_rename(
        &self,
        server: ServerId,
        role: RoleId,
        states: &dyn ServerStates,
    ) -> Option<String> {
        let state = self.tab_to_change(server, AdminTab::Roles, states)?;
        Some(state.roles().get(role)?.name.to_string())
    }

    /// May this role be deleted now? Never a built-in one.
    pub(super) fn may_delete_role(
        &self,
        server: ServerId,
        role: RoleId,
        states: &dyn ServerStates,
    ) -> bool {
        self.tab_to_change(server, AdminTab::Roles, states)
            .and_then(|state| state.roles().get(role))
            .is_some_and(|role| nature(role) == Nature::Created)
    }

    /// For its open field: does it still exist, and is it on screen?
    pub(super) fn role_row(
        &self,
        server: ServerId,
        role: RoleId,
        states: &dyn ServerStates,
    ) -> (bool, bool) {
        let known = states
            .state(server)
            .is_none_or(|state| state.roles().get(role).is_some());
        (
            self.slot(server).is_some() && known,
            self.admin_tab_in_front(server, AdminTab::Roles),
        )
    }

    /// Sends an acceptable name; the field waits for the answer. Nothing leaves
    /// while the server is away (F579).
    pub(super) fn save_role_name(
        &mut self,
        server: ServerId,
        role_id: RoleId,
        name: String,
    ) -> Vec<Command> {
        let online = self.slot(server).is_some_and(Slot::is_online);
        let (true, Ok(valid)) = (online, RoleName::new(&name)) else {
            return Vec::new();
        };
        let ticket = self.name_leaves(name);
        let request = RoleRequest::RenameRole {
            role_id,
            name: valid,
        };
        vec![Command::Request {
            server,
            message: ClientMessage::Roles(request),
            purpose: Purpose::Rename(EditTarget::Role(server, role_id), ticket),
        }]
    }

    /// Refusal of a name whose field is gone: in the banner (F568).
    pub(super) fn role_name_failed(&mut self, error: &RequestError) {
        let action = AdminAction::RenameRole;
        let why = refusal(action, error, self.zone);
        self.tell(Notice::new(|lang| {
            let reason = why.text(lang).to_owned();
            AdminText::Failed { action, reason }
        }));
    }
}

/// What is typed, as it would be saved.
pub(super) fn judged(typed: &str) -> Judged {
    match RoleName::new(typed.trim()) {
        Ok(name) => Ok(name.to_string()),
        Err(_) => Err(Translated::new(|lang| {
            RolesLabel::NameRule.text(lang).to_owned()
        })),
    }
}
