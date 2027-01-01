//! Rights on the members of the server that are not connected and on the
//! bans (F584): who acts on the members lists them, who bans lists the bans.

use super::{Acquaintance, Action, Denied, Powers, authorize, sees_everybody};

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

/// Does a session learn how many members there are (X207)?
pub(crate) fn sees_member_count(powers: Powers) -> bool {
    sees_everybody(powers)
}

/// Why the lists of the members changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ListChange {
    /// A role was changed, or someone of the staff left.
    Any,
    /// Some members left, none of the staff.
    Strangers,
    /// Who is of the staff: told to those alone whose list is made of it.
    Staff,
    /// Something of a member whom whoever lists knows so.
    Member(Acquaintance),
    /// The same, for a ban or its end.
    Ban(Acquaintance),
}

/// Does `members_changed` go to someone with these powers? To whoever lists the
/// members and whose lists may have changed: a visitor who does learns nothing
/// of the comings and goings of a stranger (F602, X204).
pub(crate) fn hears(powers: Powers, change: ListChange) -> bool {
    let lists = match change {
        ListChange::Any => true,
        ListChange::Strangers => sees_everybody(powers),
        ListChange::Staff => !sees_everybody(powers),
        ListChange::Member(known) => known.is_known(),
        ListChange::Ban(known) => known.is_known() || authorize_bans(powers).is_ok(),
    };
    lists && sees_members(powers)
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

    /// F602, X204: a visitor who lists the members is told of the staff alone,
    /// and of the bans they manage; whoever sees the members, of everybody.
    #[test]
    fn the_lists_of_a_visitor_change_with_the_staff_alone() {
        use Acquaintance::{Known, Named, Present, Stranger};
        let heard = |powers: Powers| {
            let changes = [
                ListChange::Any,
                ListChange::Strangers,
                ListChange::Staff,
                ListChange::Member(Known),
                ListChange::Member(Present),
                ListChange::Member(Named),
                ListChange::Member(Stranger),
                ListChange::Ban(Known),
                ListChange::Ban(Stranger),
            ];
            changes.map(|change| hears(powers, change))
        };
        let gives = Powers::with(ServerRight::GiveRoles);
        let told = [true, false, true, true, false, false, false, true, false];
        assert_eq!(heard(gives), told);
        let manages = Powers::with(ServerRight::ManageMembers);
        let told = [true, false, true, true, false, false, false, true, true];
        assert_eq!(heard(manages), told);
        let told = [true, true, false, true, false, false, false, true, true];
        assert_eq!(heard(Powers::admin()), told);
        assert_eq!(heard(Powers::member()), [false; 9]);
    }
}
