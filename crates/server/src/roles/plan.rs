//! What a change makes of the list of the roles (F592, F593, F595, F596): pure
//! rules, without the database.

use disvoice_protocol::{
    MAX_ROLES, Position, RightState, RoleColor, RoleId, RoleKind, RoleName, ServerRight,
};

use crate::rights::{OwnRights, Role, descends_from};

/// Role to create.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NewRole {
    /// Name.
    pub(crate) name: RoleName,
    /// Color.
    pub(crate) color: RoleColor,
    /// Role whose rights it has too.
    pub(crate) parent: RoleId,
}

/// Change of the roles asked for by an admin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum RoleEdit {
    Create(NewRole),
    Rename(RoleId, RoleName),
    SetColor(RoleId, RoleColor),
    /// Place among the created roles, from the highest.
    Move(RoleId, Position),
    SetParent(RoleId, RoleId),
    SetRight(RoleId, ServerRight, RightState),
    Delete(RoleId),
}

/// What a change of the roles may do to who sees the channels, for which an
/// agreement is asked first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Asks {
    /// Nothing: no role that there was sees more, nor less.
    Nothing,
    /// Another parent opens what it sees (F609).
    Opened,
    /// This role is deleted, which closes what its list alone showed (F596).
    Deleted(RoleId),
}

impl RoleEdit {
    /// What must be looked at before it is written.
    pub(super) fn asks(&self) -> Asks {
        match self {
            Self::Create(_)
            | Self::Rename(..)
            | Self::SetColor(..)
            | Self::Move(..)
            | Self::SetRight(..) => Asks::Nothing,
            Self::SetParent(..) => Asks::Opened,
            Self::Delete(id) => Asks::Deleted(*id),
        }
    }
}

/// Why a change is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub(crate) enum RoleRefused {
    /// No such role, or no such parent.
    #[error("unknown role")]
    Unknown,
    /// A built-in role neither moves, nor goes, nor has a parent.
    #[error("built-in role")]
    BuiltIn,
    /// The admins and the visitors are nobody's parent.
    #[error("role that cannot be a parent")]
    Parent,
    /// The parent has the rights of the role already, or is it.
    #[error("the parent descends from the role")]
    Cycle,
    /// The admins have every right, the visitors none of their own.
    #[error("role without rights to set")]
    Rights,
    /// Another role has this name.
    #[error("name of a role already taken")]
    NameTaken,
    /// The server has as many roles as it can.
    #[error("too many roles")]
    TooMany,
}

/// What to write.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Plan {
    /// To create, then to insert at this rank.
    Create(NewRole, usize),
    /// All the roles, in their new order.
    Save(Vec<Role>),
    /// All the roles that stay, then the one to delete.
    Delete(Vec<Role>, RoleId),
}

/// What `edit` makes of `list`, the highest role first.
pub(super) fn plan(list: &[Role], edit: RoleEdit) -> Result<Plan, RoleRefused> {
    match edit {
        RoleEdit::Create(role) => {
            require_free_name(list, &role.name, None)?;
            require_parent(list, role.parent)?;
            if list.len() >= MAX_ROLES {
                return Err(RoleRefused::TooMany);
            }
            let rank = rank_above(list, role.parent)?;
            Ok(Plan::Create(role, rank))
        }
        RoleEdit::Rename(id, name) => {
            require_free_name(list, &name, Some(id))?;
            change(list, id, |role| role.name = name)
        }
        RoleEdit::SetColor(id, color) => change(list, id, |role| role.color = color),
        RoleEdit::Move(id, position) => move_role(list, id, position),
        RoleEdit::SetParent(id, parent) => {
            require_custom(list, id)?;
            require_parent(list, parent)?;
            if descends_from(list, parent, id) {
                return Err(RoleRefused::Cycle);
            }
            change(list, id, |role| role.parent = Some(parent))
        }
        RoleEdit::SetRight(id, right, state) => match find(list, id)?.kind {
            RoleKind::Admin | RoleKind::Visitor => Err(RoleRefused::Rights),
            RoleKind::Everyone | RoleKind::Custom => change(list, id, |role| {
                role.rights = set(role.rights, right, state)
            }),
        },
        RoleEdit::Delete(id) => delete(list, id),
    }
}

fn find(list: &[Role], id: RoleId) -> Result<&Role, RoleRefused> {
    let role = list.iter().find(|role| role.id == id);
    role.ok_or(RoleRefused::Unknown)
}

fn require_custom(list: &[Role], id: RoleId) -> Result<&Role, RoleRefused> {
    let role = find(list, id)?;
    match role.kind {
        RoleKind::Custom => Ok(role),
        RoleKind::Admin | RoleKind::Visitor | RoleKind::Everyone => Err(RoleRefused::BuiltIn),
    }
}

fn require_parent(list: &[Role], id: RoleId) -> Result<(), RoleRefused> {
    match find(list, id)?.kind {
        RoleKind::Everyone | RoleKind::Custom => Ok(()),
        RoleKind::Admin | RoleKind::Visitor => Err(RoleRefused::Parent),
    }
}

/// Does no other role than `but` have this name, whatever its case?
fn require_free_name(
    list: &[Role],
    name: &RoleName,
    but: Option<RoleId>,
) -> Result<(), RoleRefused> {
    let mut others = list.iter().filter(|role| Some(role.id) != but);
    if others.any(|role| role.name.key() == name.key()) {
        return Err(RoleRefused::NameTaken);
    }
    Ok(())
}

/// Rank of a new role: just above its parent, or above the visitors when its
/// parent is everybody (F595).
fn rank_above(list: &[Role], parent: RoleId) -> Result<usize, RoleRefused> {
    let below = match find(list, parent)?.kind {
        RoleKind::Everyone => list.iter().position(|role| role.kind == RoleKind::Visitor),
        RoleKind::Custom | RoleKind::Admin | RoleKind::Visitor => {
            list.iter().position(|role| role.id == parent)
        }
    };
    below.ok_or(RoleRefused::Unknown)
}

fn change(list: &[Role], id: RoleId, change: impl FnOnce(&mut Role)) -> Result<Plan, RoleRefused> {
    let mut list = list.to_vec();
    let role = list.iter_mut().find(|role| role.id == id);
    change(role.ok_or(RoleRefused::Unknown)?);
    Ok(Plan::Save(list))
}

fn set(rights: OwnRights, right: ServerRight, state: RightState) -> OwnRights {
    let others = rights.iter().filter(|own| *own != right);
    let given = match state {
        RightState::Given => Some(right),
        RightState::NotGiven => None,
    };
    let rights: Vec<ServerRight> = others.chain(given).collect();
    OwnRights::of(&rights)
}

/// The built-in roles keep their place around the created ones.
fn move_role(list: &[Role], id: RoleId, position: Position) -> Result<Plan, RoleRefused> {
    let moved = require_custom(list, id)?.clone();
    let mut list: Vec<Role> = list.iter().filter(|role| role.id != id).cloned().collect();
    let custom = |role: &Role| role.kind == RoleKind::Custom;
    let visitor = list.iter().position(|role| role.kind == RoleKind::Visitor);
    let first = list.iter().position(custom).or(visitor);
    let first = first.ok_or(RoleRefused::Unknown)?;
    let others = list.iter().filter(|role| custom(role)).count();
    let place = usize::try_from(position.0).unwrap_or(usize::MAX);
    list.insert(first + place.min(others), moved);
    Ok(Plan::Save(list))
}

/// The children of the deleted role go to its parent (F596).
fn delete(list: &[Role], id: RoleId) -> Result<Plan, RoleRefused> {
    let parent = require_custom(list, id)?.parent;
    let others = list.iter().filter(|role| role.id != id);
    let adopted = others.map(|role| match role.parent {
        Some(gone) if gone == id => Role {
            parent,
            ..role.clone()
        },
        Some(_) | None => role.clone(),
    });
    Ok(Plan::Delete(adopted.collect(), id))
}

#[cfg(test)]
mod tests;
