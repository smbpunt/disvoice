//! The roles in SQLite, and who has them. They are read whole, kept until a
//! write touches them, and shared as they are with whoever judges.

use std::sync::Arc;

use disvoice_protocol::{
    PublicKey, RoleColor, RoleId, RoleKind, RoleName, ServerRight, Timestamp, UserId,
};
use rusqlite::{Connection, params};

use super::{SqliteStore, decode, id_from_sql, id_to_sql};
use crate::rights::{OwnRights, Role, Roles};
use crate::roles::{NewRole, RolesReader};
use crate::storage::StoreError;

fn color_to_sql(color: RoleColor) -> &'static str {
    match color {
        RoleColor::White => "white",
        RoleColor::Blue => "blue",
        RoleColor::Green => "green",
        RoleColor::Purple => "purple",
        RoleColor::Pink => "pink",
        RoleColor::Orange => "orange",
        RoleColor::Turquoise => "turquoise",
        RoleColor::Yellow => "yellow",
        RoleColor::Gray => "gray",
    }
}

fn right_to_sql(right: ServerRight) -> &'static str {
    match right {
        ServerRight::ManageChannels => "manage_channels",
        ServerRight::ModerateMessages => "moderate_messages",
        ServerRight::ModerateVoice => "moderate_voice",
        ServerRight::ManageMembers => "manage_members",
        ServerRight::GiveRoles => "give_roles",
        ServerRight::ManageGifs => "manage_gifs",
        ServerRight::SeeMembers => "see_members",
    }
}

fn kind_to_sql(kind: RoleKind) -> &'static str {
    match kind {
        RoleKind::Admin => "admin",
        RoleKind::Visitor => "visitor",
        RoleKind::Everyone => "everyone",
        RoleKind::Custom => "custom",
    }
}

const KINDS: [RoleKind; 4] = [
    RoleKind::Admin,
    RoleKind::Visitor,
    RoleKind::Everyone,
    RoleKind::Custom,
];

/// The value of `all` written `text`.
fn known<T: Copy>(all: &[T], written: fn(T) -> &'static str, text: &str) -> Result<T, StoreError> {
    let mut all = all.iter().copied();
    all.find(|value| written(*value) == text)
        .ok_or_else(|| StoreError::Corrupt(format!("unknown value of a role: {text}")))
}

type RoleRow = (i64, String, String, String, Option<i64>);

impl SqliteStore {
    /// The roles are read again by the next who needs them.
    pub(super) fn forget_roles(&self) {
        self.roles.replace(None);
    }

    fn role_list(&self) -> Result<Vec<Role>, StoreError> {
        let mut statement = self.connection.prepare_cached(
            "SELECT id, name, kind, color, parent_id FROM roles ORDER BY position, id",
        )?;
        let rows = statement.query_map([], |row| {
            let row: RoleRow = (
                row.get(0)?,
                row.get(1)?,
                row.get(2)?,
                row.get(3)?,
                row.get(4)?,
            );
            Ok(row)
        })?;
        rows.map(|row| {
            let (id, name, kind, color, parent) = row?;
            Ok(Role {
                id: id_from_sql(id)?,
                name: decode(RoleName::new(name))?,
                color: known(&RoleColor::ALL, color_to_sql, &color)?,
                kind: known(&KINDS, kind_to_sql, &kind)?,
                parent: parent.map(id_from_sql).transpose()?,
                rights: self.own_rights(id)?,
            })
        })
        .collect()
    }

    fn own_rights(&self, role: i64) -> Result<OwnRights, StoreError> {
        let mut statement = self
            .connection
            .prepare_cached("SELECT right FROM role_rights WHERE role_id = ?1")?;
        let rows = statement.query_map([role], |row| row.get::<_, String>(0))?;
        let rights = rows.map(|right| known(&ServerRight::ALL, right_to_sql, &right?));
        let rights = rights.collect::<Result<Vec<_>, StoreError>>()?;
        Ok(OwnRights::of(&rights))
    }

    /// Every known identity with each of its roles; once without any for a
    /// visitor.
    fn given_roles(&self) -> Result<Vec<(UserId, Option<RoleId>)>, StoreError> {
        let mut statement = self.connection.prepare_cached(
            "SELECT u.id, h.role_id FROM users u
             LEFT JOIN role_holders h ON h.public_key = u.public_key",
        )?;
        let rows = statement.query_map([], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, Option<i64>>(1)?))
        })?;
        rows.map(|row| {
            let (user, role) = row?;
            Ok((id_from_sql(user)?, role.map(id_from_sql).transpose()?))
        })
        .collect()
    }

    /// Creates a role without any right, below all the others: the list saved
    /// next gives it its place.
    pub(crate) fn insert_role(&mut self, role: &NewRole) -> Result<RoleId, StoreError> {
        self.connection.execute(
            "INSERT INTO roles (name, name_key, kind, color, parent_id, position)
             VALUES (?1, ?2, 'custom', ?3, ?4, (SELECT COUNT(*) FROM roles))",
            params![
                role.name.as_str(),
                role.name.key().as_str(),
                color_to_sql(role.color),
                id_to_sql(role.parent)?
            ],
        )?;
        self.touch_roles();
        id_from_sql(self.connection.last_insert_rowid())
    }

    /// Stores these roles, all those that exist, in this order. Their kind
    /// never changes.
    pub(crate) fn save_roles(&mut self, roles: &[Role]) -> Result<(), StoreError> {
        // Savepoint: it nests in the transaction of the caller, if any.
        let transaction = self.connection.savepoint()?;
        for (position, role) in (0_i64..).zip(roles) {
            transaction.execute(
                "UPDATE roles SET name = ?2, name_key = ?3, color = ?4, parent_id = ?5,
                 position = ?6 WHERE id = ?1",
                params![
                    id_to_sql(role.id)?,
                    role.name.as_str(),
                    role.name.key().as_str(),
                    color_to_sql(role.color),
                    role.parent.map(id_to_sql).transpose()?,
                    position
                ],
            )?;
            save_rights(&transaction, role)?;
        }
        transaction.commit()?;
        self.touch_roles();
        Ok(())
    }

    /// Deletes a role, that no other has as its parent; those who had it lose
    /// it (F596).
    pub(crate) fn delete_role(&mut self, id: RoleId) -> Result<(), StoreError> {
        self.connection
            .execute("DELETE FROM roles WHERE id = ?1", [id_to_sql(id)?])?;
        self.touch_roles();
        Ok(())
    }

    /// Gives a role to an identity, known or not; no effect if it has it.
    pub(crate) fn add_holder(
        &mut self,
        key: &PublicKey,
        role: RoleId,
        now: Timestamp,
    ) -> Result<(), StoreError> {
        self.connection.execute(
            "INSERT INTO role_holders (public_key, role_id, given_at) VALUES (?1, ?2, ?3)
             ON CONFLICT (public_key, role_id) DO NOTHING",
            params![key.as_bytes().as_slice(), id_to_sql(role)?, now.0],
        )?;
        self.touch_roles();
        Ok(())
    }

    /// Takes a role back from an identity; no effect if it does not have it.
    pub(crate) fn remove_holder(
        &mut self,
        key: &PublicKey,
        role: RoleId,
    ) -> Result<(), StoreError> {
        self.connection.execute(
            "DELETE FROM role_holders WHERE public_key = ?1 AND role_id = ?2",
            params![key.as_bytes().as_slice(), id_to_sql(role)?],
        )?;
        self.touch_roles();
        Ok(())
    }
}

fn save_rights(transaction: &Connection, role: &Role) -> Result<(), StoreError> {
    let id = id_to_sql(role.id)?;
    transaction
        .prepare_cached("DELETE FROM role_rights WHERE role_id = ?1")?
        .execute([id])?;
    for right in role.rights.iter() {
        transaction
            .prepare_cached("INSERT INTO role_rights (role_id, right) VALUES (?1, ?2)")?
            .execute(params![id, right_to_sql(right)])?;
    }
    Ok(())
}

impl RolesReader for SqliteStore {
    fn roles_now(&self) -> Result<Arc<Roles>, StoreError> {
        if let Some(roles) = self.roles.borrow().as_ref() {
            return Ok(Arc::clone(roles));
        }
        let roles = Arc::new(Roles::new(self.role_list()?, self.given_roles()?));
        self.roles.replace(Some(Arc::clone(&roles)));
        Ok(roles)
    }
}

#[cfg(test)]
mod tests;
