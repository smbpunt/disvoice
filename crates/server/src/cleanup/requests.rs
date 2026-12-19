//! Storage requests of the admins (F255 to F259): view of the storage,
//! plan and application of a cleanup, limits. The right is checked first,
//! for each of them, by `rights` (`Action::ManageStorage`).

use disvoice_protocol::{
    ApplyCleanup, CleanupReport, CleanupTarget, DeletionPolicy, ErrorCode, FileLimits, RequestId,
    ServerMessage, StorageLimits,
};

use super::{apply, report};
use crate::administration::LimitsWriter;
use crate::hub::Scope;
use crate::net::dispatch::Caller;
use crate::net::{Context, internal};
use crate::rights::{Action, authorize};

/// `fetch_storage`: answers `storage` to the caller.
pub(crate) async fn fetch_storage(
    context: &Context,
    caller: Caller,
    request_id: RequestId,
) -> Result<(), ErrorCode> {
    authorize(caller.role, Action::ManageStorage)?;
    report::send(context, caller.user_id, request_id).await
}

/// `plan_cleanup`: answers `cleanup_plan`, without touching anything.
pub(crate) async fn plan_cleanup(
    context: &Context,
    caller: Caller,
    request_id: RequestId,
    target: CleanupTarget,
) -> Result<(), ErrorCode> {
    authorize(caller.role, Action::ManageStorage)?;
    served(target)?;
    let count = apply::preview(context, target).await?;
    let report = CleanupReport {
        request_id,
        target,
        count,
    };
    let message = ServerMessage::CleanupPlan(report);
    context
        .hub
        .send_to(caller.user_id, message)
        .await
        .map_err(internal)
}

/// `apply_cleanup`: removes, answers `cleanup_applied` with what really
/// left. `deletions: "refuse"` is always refused: a cleanup deletes.
pub(crate) async fn apply_cleanup(
    context: &Context,
    caller: Caller,
    request_id: RequestId,
    request: ApplyCleanup,
) -> Result<(), ErrorCode> {
    authorize(caller.role, Action::ManageStorage)?;
    match request.deletions {
        DeletionPolicy::Refuse => return Err(ErrorCode::DeletionsNotAllowed),
        DeletionPolicy::Allow => {}
    }
    let target = CleanupTarget::from(request.target);
    served(target)?;
    let count = apply::run(context, target).await?;
    let report = CleanupReport {
        request_id,
        target,
        count,
    };
    let message = ServerMessage::CleanupApplied(report);
    context
        .hub
        .send_to(caller.user_id, message)
        .await
        .map_err(internal)
}

/// Provisional (T119): the cleanup of the direct messages comes with T126;
/// until then it answers `invalid_state`, after the right.
fn served(target: CleanupTarget) -> Result<(), ErrorCode> {
    if matches!(target, CleanupTarget::DirectMessagesOlderThan { .. }) {
        Err(ErrorCode::InvalidState)
    } else {
        Ok(())
    }
}

/// `set_storage_limits`: stores, broadcasts `file_limits_changed` to
/// everyone, then computes the alert again (the total quota or the
/// threshold changed, F267). A total quota set by the environment only
/// accepts its own value (F271).
pub(crate) async fn set_storage_limits(
    context: &Context,
    caller: Caller,
    limits: StorageLimits,
) -> Result<(), ErrorCode> {
    authorize(caller.role, Action::ManageStorage)?;
    context.total_quota.allows(limits.total_quota_bytes)?;
    // Beyond what the database holds: refused like an invalid value.
    if !crate::files::storable_limits(&limits) {
        return Err(ErrorCode::MalformedMessage);
    }
    context
        .database
        .call(move |db| db.set_storage_limits(limits))
        .await
        .map_err(internal)?
        .map_err(internal)?;
    let limits = FileLimits {
        max_file_bytes: limits.max_file_bytes,
    };
    let message = ServerMessage::FileLimitsChanged { limits };
    context
        .hub
        .broadcast(Scope::Everyone, message)
        .await
        .map_err(internal)?;
    crate::files::refresh_alert(context).await;
    Ok(())
}
