//! Attenuation of the priority speaker (F437, F438): the request of an
//! admin, and its announcement after any change, by a request or by a
//! configuration.

use disvoice_protocol::{ErrorCode, PriorityAttenuation, PriorityEvent, ServerMessage};

use crate::administration::LimitsWriter;
use crate::hub::Scope;
use crate::net::dispatch::Caller;
use crate::net::{Context, internal};
use crate::rights::{Action, authorize};
use crate::server_info::SettingsStore;
use crate::storage::StoreError;
use crate::voice::requests::current_role;

/// `set_priority_attenuation`: stores, then tells everyone. The value
/// already set changes nothing and tells nobody.
pub(crate) async fn set(
    context: &Context,
    caller: Caller,
    percent: PriorityAttenuation,
) -> Result<(), ErrorCode> {
    // Role from the registry: a very recent demotion already counts.
    let role = current_role(context, caller).await?;
    authorize(role, Action::ManageServer)?;
    let changed = context
        .database
        .call(move |store| {
            if store.server_settings()?.priority_attenuation == percent {
                return Ok::<_, StoreError>(false);
            }
            store.set_priority_attenuation(percent)?;
            Ok(true)
        })
        .await
        .map_err(internal)?
        .map_err(internal)?;
    if changed {
        publish(context, percent).await?;
    }
    Ok(())
}

/// `priority_attenuation_changed` to everyone after `written` was stored,
/// with the value stored now: the listeners lower the others themselves. If
/// it cannot be read again, `written` is told rather than nothing.
pub(crate) async fn publish(
    context: &Context,
    written: PriorityAttenuation,
) -> Result<(), ErrorCode> {
    let read = async { Ok(current(context).await.unwrap_or(written)) };
    let send = async |percent| {
        let changed = PriorityEvent::PriorityAttenuationChanged { percent };
        let message = ServerMessage::Priority(changed);
        let sent = context.hub.broadcast(Scope::Everyone, message);
        sent.await.map_err(internal)
    };
    context.announcements.in_turn(read, send).await
}

/// Attenuation stored now.
async fn current(context: &Context) -> Result<PriorityAttenuation, ErrorCode> {
    let settings = context
        .database
        .call(|store| store.server_settings())
        .await
        .map_err(internal)?
        .map_err(internal)?;
    Ok(settings.priority_attenuation)
}
