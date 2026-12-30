//! Rights on the members of the server that are not connected and on the
//! bans (F584): admins only, who moderate them.

use disvoice_protocol::Role;

use super::{Action, Denied, authorize};

/// Authorizes a caller of this role to list the offline members and the
/// bans.
pub(crate) fn authorize_members(role: Role) -> Result<(), Denied> {
    authorize(role, Action::Moderate)
}

/// Does a session of this role receive `members_changed`? Whoever can list
/// the members.
pub(crate) fn sees_members(role: Role) -> bool {
    authorize_members(role).is_ok()
}

#[cfg(test)]
mod tests {
    use disvoice_protocol::ErrorCode;

    use super::*;

    #[test]
    fn only_admins_list_the_members() {
        assert_eq!(authorize_members(Role::Admin), Ok(()));
        let refused = authorize_members(Role::Member).unwrap_err();
        assert_eq!(ErrorCode::from(refused), ErrorCode::Forbidden);
        assert!(sees_members(Role::Admin));
        assert!(!sees_members(Role::Member));
    }
}
