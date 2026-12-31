//! Rights on the storage (F255 to F260): who is bound by the quota of a
//! member, and who sees the storage alert. Setting the quotas, seeing the
//! storage and cleaning up are `Action::ManageStorage`.

use disvoice_protocol::StorageAlert;

use super::{Action, Powers, decide};

/// Is someone with these powers bound by the quota of a member (F259)? Admins
/// are not.
pub(crate) fn bound_by_member_quota(powers: Powers) -> bool {
    !decide(powers, Action::ManageStorage).is_allowed()
}

/// Does someone with these powers see the storage and its alert (F255, F260)?
pub(crate) fn sees_storage(powers: Powers) -> bool {
    decide(powers, Action::ManageStorage).is_allowed()
}

/// Storage alert as someone with these powers sees it (F260): the admins, who see
/// the storage, get it; a member always gets `none`.
pub(crate) fn storage_alert_for(powers: Powers, alert: StorageAlert) -> StorageAlert {
    if sees_storage(powers) {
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
        assert!(bound_by_member_quota(Powers::member()));
        assert!(!bound_by_member_quota(Powers::admin()));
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
        assert_eq!(storage_alert_for(Powers::admin(), alert), alert);
        assert_eq!(
            storage_alert_for(Powers::member(), alert),
            StorageAlert::None
        );
    }
}
