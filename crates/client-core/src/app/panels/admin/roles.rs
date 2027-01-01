//! "Roles" tab of the administration (F592): the role to create, and the one
//! whose settings are open.

use disvoice_protocol::RoleId;

use super::super::super::field_text::{FieldText, Revisions};
use super::super::super::member_lists::holders::RoleHolders;
use super::super::super::model::admin::roles::RoleOrder;
use super::super::super::palette::NamedColor;

/// State of the tab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RolesPanel {
    pub(crate) new_name: FieldText,
    pub(crate) new_color: NamedColor,
    /// `None`, or a role that is gone: everybody's.
    pub(crate) new_parent: Option<RoleId>,
    /// Role whose settings are open.
    pub(crate) settings: Option<RoleId>,
    /// The offline ones who have it; `None` for everybody's role.
    pub(crate) holders: Option<RoleHolders>,
    /// Order a move was asked on: until the server gives another one, an arrow
    /// would start from a place already left (F595).
    pub(crate) moving: Option<RoleOrder>,
}

impl RolesPanel {
    pub(super) fn new(revisions: &mut Revisions) -> Self {
        Self {
            new_name: FieldText::written("", revisions),
            new_color: NamedColor::Blue,
            new_parent: None,
            settings: None,
            holders: None,
            moving: None,
        }
    }
}
