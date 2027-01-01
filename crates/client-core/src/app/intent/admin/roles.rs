//! Actions of the "Roles" tab of the administration (F592 to F595).

use disvoice_protocol::{RightState, RoleId, ServerRight};

use super::Arrow;
use crate::app::NamedColor;

/// Where a dragged role is let go, among those the admins created.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoleSpot {
    /// Right under Admin.
    First,
    /// Right over this role.
    Before(RoleId),
    /// Right under this role.
    After(RoleId),
    /// Right over the visitors.
    Last,
}

/// Action of the "Roles" tab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AdminRoleIntent {
    /// Colour of the next role created.
    SetNewColor(NamedColor),
    /// Role whose rights the next one created has too.
    SetNewParent(RoleId),
    /// Creates a role named by [`Field::NewRole`](crate::app::Field::NewRole).
    Create,
    /// The gear: the settings of this role.
    OpenSettings(RoleId),
    /// Closes them.
    CloseSettings,
    /// A role starts being dragged: what waits for a second press no longer
    /// does.
    Lift,
    /// A role let go there (F595).
    Drop(RoleId, RoleSpot),
    /// An arrow of the keyboard on the handle of a role (F595).
    Push(RoleId, Arrow),
    /// Deletes a role: what the second press of its trash sends (F569).
    Delete(RoleId),
    /// Changes the colour of a role.
    SetColor(RoleId, NamedColor),
    /// Changes the parent of a role, the second one.
    SetParent(RoleId, RoleId),
    /// Gives a right to a role, or takes it back.
    SetRight(RoleId, ServerRight, RightState),
}
