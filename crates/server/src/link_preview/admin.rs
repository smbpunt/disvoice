//! The settings of the link previews from a client (F398, F399):
//! `get_link_preview_settings` and `set_link_preview_settings`, for the
//! admins (`rights`). After every change, by a client or by the
//! configuration file, the admins receive `link_preview_settings`, and
//! everyone `server_features_changed` when the state changed. Disabling
//! erases nothing; a new list applies to the next loads only.

use disvoice_protocol::{
    ErrorCode, LinkPreviewEvent, LinkPreviewSettings, PreviewDomains, ServerMessage,
};

use super::domains::{DomainLists, is_canonical};
use super::settings::{PreviewSettings, PreviewSettingsReader, PreviewSettingsWriter};
use crate::hub::Scope;
use crate::net::dispatch::Caller;
use crate::net::{Context, internal};
use crate::provisioning::Atomic;
use crate::rights;
use crate::server_info::SettingsStore;
use crate::storage::{SqliteStore, StoreError};

/// `get_link_preview_settings`: the settings, to the requester alone, right
/// after their `ack`.
pub(crate) async fn get(context: &Context, caller: Caller) -> Result<(), ErrorCode> {
    rights::authorize_preview_settings(caller.role)?;
    let settings = read(context).await?;
    let message = settings_message(&settings);
    let sent = context.hub.send_to(caller.user_id, message);
    sent.await.map_err(internal)
}

/// `set_link_preview_settings`: replaces the three settings. A domain that
/// is not in the form the server keeps is refused (`malformed_message`,
/// like a domain that the protocol refuses), nothing changed.
pub(crate) async fn set(
    context: &Context,
    caller: Caller,
    wanted: LinkPreviewSettings,
) -> Result<(), ErrorCode> {
    rights::authorize_preview_settings(caller.role)?;
    let domains = DomainLists {
        allowed: canonical(wanted.allowed_domains)?,
        blocked: canonical(wanted.blocked_domains)?,
    };
    let state = wanted.state;
    let changed = run(context, move |store| {
        store.atomically(|store| {
            let before = store.preview_settings()?;
            store.set_preview_state(state)?;
            store.set_preview_domains(&domains)?;
            Ok(before.state() != state)
        })
    })
    .await?;
    publish(context, changed).await
}

/// The domains of a request, each in the form the server keeps.
fn canonical(domains: PreviewDomains) -> Result<PreviewDomains, ErrorCode> {
    if domains.as_slice().iter().all(is_canonical) {
        Ok(domains)
    } else {
        Err(ErrorCode::MalformedMessage)
    }
}

/// Tells a change of the settings: `link_preview_settings` to the admins,
/// and `server_features_changed` to everyone if `state_changed` (F399).
pub(crate) async fn publish(context: &Context, state_changed: bool) -> Result<(), ErrorCode> {
    let settings = read(context).await?;
    let message = settings_message(&settings);
    let sent = context.hub.broadcast(Scope::PreviewSettings, message);
    sent.await.map_err(internal)?;
    if state_changed {
        let server = run(context, |store| store.server_settings()).await?;
        crate::direct::publish_features(context, server.features()).await?;
    }
    Ok(())
}

async fn read(context: &Context) -> Result<PreviewSettings, ErrorCode> {
    run(context, |store| store.preview_settings()).await
}

/// Runs `job` on the database thread; any failure is internal.
async fn run<R: Send + 'static>(
    context: &Context,
    job: impl FnOnce(&mut SqliteStore) -> Result<R, StoreError> + Send + 'static,
) -> Result<R, ErrorCode> {
    let result = context.database.call(job).await.map_err(internal)?;
    result.map_err(internal)
}

fn settings_message(settings: &PreviewSettings) -> ServerMessage {
    ServerMessage::LinkPreview(LinkPreviewEvent::LinkPreviewSettings(settings.to_wire()))
}
