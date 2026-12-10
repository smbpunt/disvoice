//! Les trois requêtes de configuration du protocole, autorisées par
//! `Action::ManageConfig` ; leurs réponses vont au seul demandeur.

use disvoice_protocol::{ConfigText, DeletionPolicy, ErrorCode, ServerMessage};

use super::{
    ApplyRequest, BACKUP_DIR, ProvisioningError, Stamp, WireRevision, apply_text, current_config,
    effects, plan_text,
};
use crate::net::dispatch::Caller;
use crate::net::{Context, internal};
use crate::rights::{Action, authorize};

/// `get_config` : la configuration courante, au seul demandeur (F87).
pub(crate) async fn get_config(context: &Context, caller: Caller) -> Result<(), ErrorCode> {
    authorize(caller.role, Action::ManageConfig)?;
    let network = context.network.clone();
    let (toml, revision) = context
        .database
        .call(move |store| current_config(store, &network))
        .await
        .map_err(internal)??;
    let revision = revision.into();
    reply(context, caller, ServerMessage::Config { toml, revision }).await
}

/// `plan_config` : ce qu'appliquer ce TOML changerait, sans rien modifier
/// (F88).
pub(crate) async fn plan_config(
    context: &Context,
    caller: Caller,
    toml: ConfigText,
    base: WireRevision,
) -> Result<(), ErrorCode> {
    authorize(caller.role, Action::ManageConfig)?;
    let network = context.network.clone();
    let planned = context
        .database
        .call(move |store| plan_text(store, &network, toml.as_str(), base))
        .await
        .map_err(internal)??;
    let message = ServerMessage::ConfigPlan {
        revision: planned.revision.into(),
        changes: planned.changes,
    };
    reply(context, caller, message).await
}

/// `apply_config` : applique ce TOML en entier ou pas du tout (F83, F84,
/// F89), répond au demandeur puis annonce les effets à chacun.
pub(crate) async fn apply_config(
    context: &Context,
    caller: Caller,
    toml: ConfigText,
    base: WireRevision,
    deletions: DeletionPolicy,
) -> Result<(), ErrorCode> {
    authorize(caller.role, Action::ManageConfig)?;
    let network = context.network.clone();
    let request = ApplyRequest {
        text: toml.into_inner(),
        base,
        deletions,
        stamp: Stamp {
            now: context.clock.now(),
            author: Some(caller.user_id),
        },
        backup_dir: context.data_dir.join(BACKUP_DIR),
    };
    let revisions = context.layout_revisions.clone();
    // Numérotée dans le thread de la base, comme toute disposition écrite.
    let (outcome, revision) = context
        .database
        .call(move |store| {
            let outcome = apply_text(store, &network, &request)?;
            Ok::<_, ProvisioningError>((outcome, revisions.next()))
        })
        .await
        .map_err(internal)??;
    tracing::info!(
        "configuration appliquée par l'utilisateur {} :\n{}",
        caller.user_id,
        outcome.summary
    );
    let message = ServerMessage::ConfigApplied {
        revision: outcome.revision.into(),
        changes: outcome.changes,
    };
    reply(context, caller, message).await?;
    effects::publish(context, outcome.effects, revision).await
}

/// Réponse au seul demandeur, juste après son `ack`.
async fn reply(context: &Context, caller: Caller, message: ServerMessage) -> Result<(), ErrorCode> {
    context
        .hub
        .send_to(caller.user_id, message)
        .await
        .map_err(internal)
}
