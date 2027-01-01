//! The roles of the server (F592 to F596): created, changed, ordered and
//! deleted by the admins, given and taken back by whoever may (F594). Each
//! request is judged and written in one job of the database thread, which then
//! publishes the new rights (`storage::publication`): the sessions are told of
//! them by the registry, never from here.

mod plan;
mod store;

use std::sync::Arc;

use disvoice_protocol::{ErrorCode, RoleId, RoleRequest, UserId};

pub(crate) use plan::NewRole;
use plan::{RoleEdit, RoleRefused};
use store::RoleError;

use crate::net::Context;
use crate::net::dispatch::Caller;
use crate::rights::{Gesture, Powers, Role, Roles};
use crate::storage::StoreError;

/// Reading of the roles and of who has them.
pub(crate) trait RolesReader {
    /// The roles at this very moment, to be read in the job that acts on them.
    fn roles_now(&self) -> Result<Arc<Roles>, StoreError>;
}

/// Writing of the list of the roles.
pub(crate) trait RolesWriter {
    /// Creates a role without any right, below all the others. The list saved
    /// next gives it its name and its place, and refuses a name taken.
    fn insert_role(&mut self, role: &NewRole) -> Result<RoleId, StoreError>;
    /// Stores these roles, all those that stay, in this order. Their kind never
    /// changes.
    fn save_roles(&mut self, roles: &[Role]) -> Result<(), StoreError>;
    /// Deletes a role: its children go to its parent, and those who had it lose
    /// it (F596).
    fn delete_role(&mut self, id: RoleId) -> Result<(), StoreError>;
}

/// What `user` may do at this very moment; nobody unknown is asked about.
pub(crate) fn powers_in<S: RolesReader>(store: &S, user: UserId) -> Result<Powers, StoreError> {
    let powers = store.roles_now()?.powers_of(user);
    powers.ok_or_else(|| StoreError::Corrupt(format!("user {user} unknown")))
}

impl From<RoleRefused> for ErrorCode {
    fn from(refused: RoleRefused) -> Self {
        match refused {
            RoleRefused::Unknown => Self::NotFound,
            RoleRefused::Cycle => Self::RoleCycle,
            RoleRefused::BuiltIn
            | RoleRefused::Parent
            | RoleRefused::Rights
            | RoleRefused::NameTaken
            | RoleRefused::TooMany => Self::InvalidState,
        }
    }
}

impl From<RoleError> for ErrorCode {
    fn from(error: RoleError) -> Self {
        match error {
            RoleError::Denied(denied) => denied.into(),
            RoleError::Refused(refused) => refused.into(),
            RoleError::UnknownTarget => Self::NotFound,
            // No role changes how long a channel is kept: nothing to count.
            RoleError::Unconfirmed(unconfirmed) => unconfirmed.into(),
            RoleError::LastAdmin => Self::InvalidState,
            RoleError::Store(error) => error.into(),
        }
    }
}

/// Handles a request on the roles.
pub(crate) async fn handle(
    context: &Context,
    caller: Caller,
    request: RoleRequest,
) -> Result<(), ErrorCode> {
    let mut agreement = None;
    let edit = match request {
        RoleRequest::GrantRole { user_id, role_id } => {
            return hand(context, caller, (user_id, Gesture::GiveRole(role_id))).await;
        }
        RoleRequest::RevokeRole { user_id, role_id } => {
            return hand(context, caller, (user_id, Gesture::TakeRole(role_id))).await;
        }
        RoleRequest::CreateRole {
            name,
            color,
            parent_id: parent,
        } => RoleEdit::Create(NewRole {
            name,
            color,
            parent,
        }),
        RoleRequest::RenameRole { role_id, name } => RoleEdit::Rename(role_id, name),
        RoleRequest::SetRoleColor { role_id, color } => RoleEdit::SetColor(role_id, color),
        RoleRequest::MoveRole { role_id, position } => RoleEdit::Move(role_id, position),
        RoleRequest::SetRoleParent {
            role_id,
            parent_id,
            confirmed,
        } => {
            agreement = confirmed;
            RoleEdit::SetParent(role_id, parent_id)
        }
        RoleRequest::SetRoleRight {
            role_id,
            right,
            state,
        } => RoleEdit::SetRight(role_id, right, state),
        RoleRequest::DeleteRole { role_id, confirmed } => {
            agreement = confirmed;
            RoleEdit::Delete(role_id)
        }
    };
    let by = caller.user_id;
    let change = context
        .run(move |db| store::edit(db, by, edit, agreement))
        .await?;
    crate::view::follow_roles(context, change, &[]).await
}

/// `grant_role` and `revoke_role`: `target` gets or loses a role. The rights
/// that the role gives are those of the instant when it is written.
async fn hand(
    context: &Context,
    caller: Caller,
    (target, gesture): (UserId, Gesture),
) -> Result<(), ErrorCode> {
    let by = caller.user_id;
    let now = context.clock.now();
    let met = context.met((by, target)).await?;
    let effect = context
        .run(move |db| store::hand(db, by, (target, met, gesture), now))
        .await?;
    tracing::info!("{gesture:?} on {target} by {by}");
    crate::view::follow_role(context, target, effect).await
}
