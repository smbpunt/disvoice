//! Whether a member can be reached by direct message (F332, F336, F337,
//! F339, F378), read from the database and decided by `rights::direct`.

use disvoice_protocol::{DirectAvailability, Timestamp, UserId};

use super::store::DirectError;
use crate::rights::{Powers, direct};
use crate::storage::{SqliteStore, StoreError};

/// May `requester`, with these powers, open a conversation with `target` at
/// `now` (`written`: their direct message was written to; always `false`
/// for a group), or add them to a group? `direct_unavailable` otherwise,
/// the same whatever the reason.
pub(super) fn check_reach(
    db: &SqliteStore,
    (requester, powers): (UserId, Powers),
    (target, written): (UserId, bool),
    now: Timestamp,
) -> Result<(), DirectError> {
    direct::can_reach(db.target(requester, target, now)?, written, powers)?;
    Ok(())
}

/// What `requester`, with these powers, can do from the profile of `target`
/// at `now` (F339, F378); `available` on their own. A block never shows
/// there.
pub(crate) fn availability(
    db: &SqliteStore,
    (requester, powers): (UserId, Powers),
    target: UserId,
    now: Timestamp,
) -> Result<DirectAvailability, StoreError> {
    if requester == target {
        return Ok(DirectAvailability::Available);
    }
    Ok(direct::availability(
        db.target(requester, target, now)?,
        powers,
    ))
}
