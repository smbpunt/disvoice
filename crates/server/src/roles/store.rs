//! Writing of the roles, on the database thread: each job reads the rights,
//! judges by them and writes in a single transaction.

use disvoice_protocol::{ImpactId, RoleKind, Timestamp, UserId};

use super::plan::{Asks, Plan, RoleEdit, RoleRefused, plan};
use super::{RolesReader, RolesWriter};
use crate::agreement::{Consequences, Unconfirmed, deletion_of, opened_by};
use crate::moderation::{AdminKeys, UserDirectory, removes_last_admin};
use crate::provisioning::Atomic;
use crate::rights::{Action, Denied, Gesture, Met, OwnRights, Role, authorize};
use crate::storage::{SqliteStore, StoreError};
use crate::view::{Access, Change, Effect};

/// Refusal of a change of the roles, or storage error.
#[derive(Debug, thiserror::Error)]
pub(super) enum RoleError {
    /// The rights do not allow it.
    #[error(transparent)]
    Denied(#[from] Denied),
    /// The rules of the list refuse it.
    #[error(transparent)]
    Refused(#[from] RoleRefused),
    /// Nobody has this identifier.
    #[error("unknown member")]
    UnknownTarget,
    /// It does what nobody agreed to (F596, F609).
    #[error(transparent)]
    Unconfirmed(#[from] Unconfirmed),
    /// The server would have no admin left (F594).
    #[error("last admin")]
    LastAdmin,
    /// Storage error.
    #[error(transparent)]
    Store(#[from] StoreError),
}

/// Changes the list of the roles for `by`, an admin; returns the rights before
/// and after. A deleted role leaves the lists of the channels (X196). What it
/// does to who sees them is written only if it is `confirmed`.
pub(super) fn edit(
    store: &mut SqliteStore,
    by: UserId,
    edit: RoleEdit,
    confirmed: Option<ImpactId>,
) -> Result<Change, RoleError> {
    store.atomically(|store| {
        authorize(store.powers_now(by)?, Action::ManageRoles)?;
        let before = Access::now(store)?;
        let known = before.roles.list();
        let asks = edit.asks();
        match plan(known, edit)? {
            Plan::Create(role, rank) => {
                let id = store.insert_role(&role)?;
                let mut list = known.to_vec();
                let created = Role {
                    id,
                    name: role.name,
                    color: role.color,
                    kind: RoleKind::Custom,
                    parent: Some(role.parent),
                    rights: OwnRights::default(),
                };
                list.insert(rank.min(list.len()), created);
                store.save_roles(&list)?;
            }
            Plan::Save(list) => store.save_roles(&list)?,
            Plan::Delete(list, id) => {
                // The children first: a parent is never missing.
                store.save_roles(&list)?;
                store.delete_role(id)?;
            }
        }
        let after = Access::now(store)?;
        match asks {
            Asks::Nothing => {}
            Asks::Opened => Consequences::Channels {
                opened: opened_by(&before, &after)?,
                shortened: Vec::new(),
            }
            .agreed(confirmed)?,
            Asks::Deleted(role) => deletion_of(role, &before, &after)?.agreed(confirmed)?,
        }
        Ok(Change { before, after })
    })
}

/// Gives a role to `target`, met so by whoever asks, or takes it back, for
/// `by`: judged on what the role gives, and on who has what, at the instant of
/// the write.
pub(super) fn hand(
    store: &mut SqliteStore,
    by: UserId,
    (target, met, gesture): (UserId, Met, Gesture),
    now: Timestamp,
) -> Result<Effect, RoleError> {
    store.atomically(|store| {
        let roles = store.roles_now()?;
        roles.act_on(by, (target, met), gesture)?;
        let user = store.user_by_id(target)?;
        let key = user.ok_or(RoleError::UnknownTarget)?.public_key;
        let held = |role| roles.holds(target, role);
        match gesture {
            Gesture::GiveRole(role) if !held(role) => {
                store.add_holder(&key, role, now)?;
                Ok(Effect::Changed)
            }
            Gesture::TakeRole(role) if held(role) => {
                let admins = roles.role(role).map(|role| role.kind) == Some(RoleKind::Admin);
                if admins && removes_last_admin(&store.admin_keys()?, &key) {
                    return Err(RoleError::LastAdmin);
                }
                store.remove_holder(&key, role)?;
                Ok(Effect::Changed)
            }
            // What they have, or have not, already. No other gesture comes here.
            _ => Ok(Effect::Unchanged),
        }
    })
}

#[cfg(test)]
mod tests;
