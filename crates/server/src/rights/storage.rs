//! Rights on the storage (F255 to F260): who is bound by the quota of a
//! member, and who sees the storage alert. Setting the quotas, seeing the
//! storage and cleaning up are `Action::ManageStorage`.

use disvoice_protocol::{Role, StorageAlert};

use super::{Action, is_allowed};

/// Is a user of this role bound by the quota of a member (F259)? Admins
/// are not.
pub(crate) fn bound_by_member_quota(role: Role) -> bool {
    !is_allowed(role, Action::ManageStorage)
}

/// Does a user of this role see the storage and its alert (F255, F260)?
pub(crate) fn sees_storage(role: Role) -> bool {
    is_allowed(role, Action::ManageStorage)
}

/// Storage alert as a user of this role sees it (F260): the admins, who see
/// the storage, get it; a member always gets `none`.
pub(crate) fn storage_alert_for(role: Role, alert: StorageAlert) -> StorageAlert {
    if sees_storage(role) {
        alert
    } else {
        StorageAlert::None
    }
}

#[cfg(test)]
mod tests {
    use disvoice_protocol::{NearLimit, Percent};

    use super::*;

    #[test]
    fn only_members_are_bound_by_the_member_quota() {
        assert!(bound_by_member_quota(Role::Member));
        assert!(!bound_by_member_quota(Role::Admin));
    }

    #[test]
    fn only_admins_see_the_alert() {
        let near = NearLimit::new(
            Some(Percent::new(80).unwrap()),
            None,
            disvoice_protocol::AlertPercent::DEFAULT,
        )
        .unwrap();
        let alert = StorageAlert::NearLimit(near);
        assert_eq!(storage_alert_for(Role::Admin, alert), alert);
        assert_eq!(storage_alert_for(Role::Member, alert), StorageAlert::None);
    }
}
