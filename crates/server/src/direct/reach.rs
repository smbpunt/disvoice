//! Whether a member can be reached by direct message (F332, F336, F337,
//! F339, F378), read from the database and decided by `rights::direct`.

use disvoice_protocol::{DirectAvailability, Role, Timestamp, UserId};

use super::rules::Pair;
use super::store::DirectError;
use crate::rights::direct;
use crate::storage::{SqliteStore, StoreError};

/// May `requester`, of role `role`, open a conversation with `target` at
/// `now` (`written`: their direct message was written to; always `false`
/// for a group), or add them to a group? `direct_unavailable` otherwise,
/// the same whatever the reason.
pub(super) fn check_reach(
    db: &SqliteStore,
    (requester, role): (UserId, Role),
    (target, written): (UserId, bool),
    now: Timestamp,
) -> Result<(), DirectError> {
    direct::can_reach(db.target(requester, target, now)?, written, role)?;
    Ok(())
}

/// Was the direct message of `first` and `second` ever written to (F339)?
pub(super) fn written_with(
    db: &SqliteStore,
    first: UserId,
    second: UserId,
) -> Result<bool, StoreError> {
    let Some(pair) = Pair::of(first, second) else {
        return Ok(false);
    };
    Ok(db.direct_of(pair)?.is_some_and(|(_, written)| written))
}

/// What `requester`, of role `role`, can do from the profile of `target`
/// at `now` (F378); `available` on their own. A block never shows there.
pub(crate) fn availability(
    db: &SqliteStore,
    (requester, role): (UserId, Role),
    target: UserId,
    now: Timestamp,
) -> Result<DirectAvailability, StoreError> {
    if requester == target {
        return Ok(DirectAvailability::Available);
    }
    let facts = db.target(requester, target, now)?;
    let written = written_with(db, requester, target)?;
    Ok(direct::availability(facts, written, role))
}
