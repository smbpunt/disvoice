//! Writing of the roles in memory.

use disvoice_protocol::{PublicKey, RoleId, RoleKind};

use super::MemoryStore;
use crate::rights::fixtures::one_per_right;
use crate::rights::{OwnRights, Role};
use crate::roles::{NewRole, RolesWriter};
use crate::storage::StoreError;

/// Roles, the highest first; those of the tests until a server starts on it.
#[derive(Debug, Clone)]
pub(super) struct MemoryRoles(pub(super) Vec<Role>);

impl Default for MemoryRoles {
    fn default() -> Self {
        Self(one_per_right())
    }
}

impl MemoryStore {
    /// Gives this role to an identity, known or not.
    pub(crate) fn give_role(&mut self, key: PublicKey, role: RoleId) {
        self.holders.push((key, role));
        self.follow_rights().expect("the roles of the tests");
    }
}

impl RolesWriter for MemoryStore {
    fn insert_role(&mut self, role: &NewRole) -> Result<RoleId, StoreError> {
        let id = super::layout::next_id(self.roles.0.iter().map(|role| role.id))?;
        self.roles.0.push(Role {
            id,
            name: role.name.clone(),
            color: role.color,
            kind: RoleKind::Custom,
            parent: Some(role.parent),
            rights: OwnRights::default(),
        });
        self.follow_rights()?;
        Ok(id)
    }

    fn save_roles(&mut self, roles: &[Role]) -> Result<(), StoreError> {
        let is_saved = |id| roles.iter().any(|role| role.id == id);
        let others = self.roles.0.iter().filter(|role| !is_saved(role.id));
        self.roles.0 = roles.iter().chain(others).cloned().collect();
        self.follow_rights()
    }

    fn delete_role(&mut self, id: RoleId) -> Result<(), StoreError> {
        let parent = self.roles.0.iter().find(|role| role.id == id);
        let parent = parent.and_then(|role| role.parent);
        self.roles.0.retain(|role| role.id != id);
        for role in &mut self.roles.0 {
            if role.parent == Some(id) {
                role.parent = parent;
            }
        }
        self.holders.retain(|(_, held)| *held != id);
        self.follow_rights()
    }
}
