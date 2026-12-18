//! Rights on the profiles (F278, F283): everyone changes their own, an
//! admin also changes the nickname of another. Reading a profile is open to
//! every session (F277).

use disvoice_protocol::{Role, UserId};

use super::{Action, Denied, Ownership, authorize};

/// Authorizes `caller`, of role `role`, to change the profile of `target`:
/// their own always, another's for an admin only (F283).
pub(crate) fn authorize_profile_change(
    role: Role,
    caller: UserId,
    target: UserId,
) -> Result<(), Denied> {
    authorize(role, Action::EditProfile(Ownership::of(caller, target)))
}

#[cfg(test)]
mod tests {
    use disvoice_protocol::ErrorCode;

    use super::*;

    fn user(id: u64) -> UserId {
        UserId::new(id).unwrap()
    }

    #[test]
    fn everyone_changes_their_own_profile() {
        for role in [Role::Member, Role::Admin] {
            assert!(authorize_profile_change(role, user(1), user(1)).is_ok());
        }
    }

    #[test]
    fn only_admins_change_the_profile_of_another() {
        assert!(authorize_profile_change(Role::Admin, user(1), user(2)).is_ok());
        let denied = authorize_profile_change(Role::Member, user(1), user(2)).unwrap_err();
        assert_eq!(ErrorCode::from(denied), ErrorCode::Forbidden);
    }
}
