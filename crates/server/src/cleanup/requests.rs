//! Storage requests of the admins (F255 to F259): view of the storage,
//! plan and application of a cleanup, limits. The right is judged first,
//! for each of them, by `rights` (`Action::ManageStorage`), and again with
//! each write.

use disvoice_protocol::{
    ApplyCleanup, CleanupReport, CleanupTarget, DeletionPolicy, ErrorCode, FileLimits, RequestId,
    ServerMessage, StorageLimits, StorageLimitsEdit,
};

use super::apply::{self, Cleaner, manages_storage};
use super::report;
use crate::administration::LimitsWriter;
use crate::hub::Scope;
use crate::net::dispatch::Caller;
use crate::net::{Context, internal};
use crate::server_info::SettingsStore;

/// `fetch_storage`: answers `storage` to the caller.
pub(crate) async fn fetch_storage(
    context: &Context,
    caller: Caller,
    request_id: RequestId,
) -> Result<(), ErrorCode> {
    context.judge(caller.user_id, manages_storage).await?;
    report::send(context, caller.user_id, request_id).await
}

/// `plan_cleanup`: answers `cleanup_plan`, without touching anything.
pub(crate) async fn plan_cleanup(
    context: &Context,
    caller: Caller,
    request_id: RequestId,
    target: CleanupTarget,
) -> Result<(), ErrorCode> {
    context.judge(caller.user_id, manages_storage).await?;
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
    context.judge(caller.user_id, manages_storage).await?;
    match request.deletions {
        DeletionPolicy::Refuse => return Err(ErrorCode::DeletionsNotAllowed),
        DeletionPolicy::Allow => {}
    }
    let target = CleanupTarget::from(request.target);
    let count = apply::run(context, target, Cleaner::Admin(caller.user_id)).await?;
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

/// `set_storage_limits`: changes the limits that the request holds, then tells
/// them. The limits already set change nothing and tell nobody. They are judged
/// as they would be after the request: a total quota set by the environment
/// only accepts its own value (F271).
pub(crate) async fn set_storage_limits(
    context: &Context,
    caller: Caller,
    edit: StorageLimitsEdit,
) -> Result<(), ErrorCode> {
    let total_quota = context.total_quota;
    let changed = context
        .run_if(caller.user_id, manages_storage, move |db| {
            let before = db.server_settings()?.limits;
            let limits = edit.applied_to(before);
            total_quota.allows(limits.total_quota_bytes)?;
            // Beyond what the database holds: refused like an invalid value.
            if !crate::files::storable_limits(&limits) {
                return Err(ErrorCode::MalformedMessage);
            }
            if limits == before {
                return Ok(None);
            }
            db.set_storage_limits(limits)?;
            Ok(Some(limits))
        })
        .await?;
    match changed {
        Some(limits) => publish_limits(context, limits).await,
        None => Ok(()),
    }
}

/// After `written` was stored, tells everyone the maximum size stored now
/// (`file_limits_changed`), then computes the alert again: the total quota or
/// the threshold may have changed (F267). If the limits cannot be read again,
/// `written` is told rather than nothing.
pub(crate) async fn publish_limits(
    context: &Context,
    written: StorageLimits,
) -> Result<(), ErrorCode> {
    let read = async {
        let stored = context.run(|db| db.server_settings()).await;
        Ok(stored.map_or(written, |settings| settings.limits))
    };
    let send = async |limits: StorageLimits| {
        let limits = FileLimits {
            max_file_bytes: limits.max_file_bytes,
        };
        let message = ServerMessage::FileLimitsChanged { limits };
        let sent = context.hub.broadcast(Scope::Everyone, message);
        sent.await.map_err(internal)
    };
    context.announcements.in_turn(read, send).await?;
    crate::files::refresh_alert(context).await;
    Ok(())
}
