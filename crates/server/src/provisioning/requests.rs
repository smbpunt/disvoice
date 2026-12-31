//! The three configuration requests of the protocol, authorized by
//! `Action::ManageConfig`; their responses go to the requester alone.

use disvoice_protocol::{ConfigEvent, ConfigText, DeletionPolicy, ErrorCode, ServerMessage};

use super::{
    ApplyRequest, BACKUP_DIR, Stamp, WireRevision, apply_text, current_config, effects, plan_text,
};
use crate::net::dispatch::Caller;
use crate::net::{Context, internal};
use crate::rights::{Action, Denied, Powers, authorize};

/// Right to read the configuration and to apply one.
fn manages(powers: Powers) -> Result<(), Denied> {
    authorize(powers, Action::ManageConfig)
}

/// `get_config`: the current configuration, to the requester alone (F87).
pub(crate) async fn get_config(context: &Context, caller: Caller) -> Result<(), ErrorCode> {
    let network = context.network.clone();
    let (toml, revision) = context
        .run_if(caller.user_id, manages, move |store| {
            current_config(store, &network)
        })
        .await?;
    let revision = revision.into();
    reply(
        context,
        caller,
        ServerMessage::Config(ConfigEvent::Config { toml, revision }),
    )
    .await
}

/// `plan_config`: what applying this TOML would change, without modifying anything
/// (F88).
pub(crate) async fn plan_config(
    context: &Context,
    caller: Caller,
    toml: ConfigText,
    base: WireRevision,
) -> Result<(), ErrorCode> {
    let (network, now) = (context.network.clone(), context.clock.now());
    let total_quota = context.total_quota;
    let planned = context
        .run_if(caller.user_id, manages, move |store| {
            plan_text(store, (&network, total_quota), toml.as_str(), base, now)
        })
        .await?;
    let message = ServerMessage::Config(ConfigEvent::ConfigPlan {
        revision: planned.revision.into(),
        changes: planned.changes,
    });
    reply(context, caller, message).await
}

/// `apply_config`: applies this TOML entirely or not at all (F83, F84,
/// F89), answers the requester then announces the effects to everyone. The
/// right is judged with the write: an admin demoted before it applies nothing.
pub(crate) async fn apply_config(
    context: &Context,
    caller: Caller,
    toml: ConfigText,
    base: WireRevision,
    deletions: DeletionPolicy,
) -> Result<(), ErrorCode> {
    let network = context.network.clone();
    let request = ApplyRequest {
        text: toml.into_inner(),
        base,
        deletions,
        total_quota: context.total_quota,
        stamp: Stamp {
            now: context.clock.now(),
            author: Some(caller.user_id),
        },
        backup_dir: context.data_dir.join(BACKUP_DIR),
    };
    let outcome = context
        .run_if(caller.user_id, manages, move |store| {
            apply_text(store, &network, &request)
        })
        .await?;
    tracing::info!(
        "configuration applied by user {}:\n{}",
        caller.user_id,
        outcome.summary
    );
    let message = ServerMessage::Config(ConfigEvent::ConfigApplied {
        revision: outcome.revision.into(),
        changes: outcome.changes,
    });
    reply(context, caller, message).await?;
    effects::publish(context, outcome.effects).await
}

/// Response to the requester alone, right after their `ack`.
async fn reply(context: &Context, caller: Caller, message: ServerMessage) -> Result<(), ErrorCode> {
    context
        .hub
        .send_to(caller.user_id, message)
        .await
        .map_err(internal)
}
