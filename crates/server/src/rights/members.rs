//! Rights on the members of the server that are not connected and on the
//! bans (F584): who acts on the members lists them, who bans lists the bans.

use super::{Action, Denied, Powers, authorize};

/// Authorizes someone to list the offline members: whoever manages them or
/// gives them roles.
pub(crate) fn authorize_members(powers: Powers) -> Result<(), Denied> {
    authorize(powers, Action::ListMembers)
}

/// Authorizes someone to list the bans and to lift one.
pub(crate) fn authorize_bans(powers: Powers) -> Result<(), Denied> {
    authorize(powers, Action::ManageBans)
}

/// Does a session receive `members_changed`? Whoever can list the members.
pub(crate) fn sees_members(powers: Powers) -> bool {
    authorize_members(powers).is_ok()
}

#[cfg(test)]
mod tests {
    use disvoice_protocol::{ErrorCode, ServerRight};

    use super::*;

    /// F584, F598: each right alone, for each list.
    #[test]
    fn the_lists_are_for_those_who_act_on_them() {
        for right in ServerRight::ALL {
            let powers = Powers::with(right);
            let (manages, gives) = (
                right == ServerRight::ManageMembers,
                right == ServerRight::GiveRoles,
            );
            assert_eq!(sees_members(powers), manages || gives, "{right:?}");
            assert_eq!(authorize_bans(powers).is_ok(), manages, "{right:?}");
        }
        assert_eq!(authorize_members(Powers::admin()), Ok(()));
        assert_eq!(authorize_bans(Powers::admin()), Ok(()));
        for refused in [authorize_members, authorize_bans] {
            let refused = refused(Powers::member()).unwrap_err();
            assert_eq!(ErrorCode::from(refused), ErrorCode::Forbidden);
        }
        assert!(!sees_members(Powers::member()));
    }
}
