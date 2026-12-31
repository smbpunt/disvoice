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

/// `get_link_preview_settings`: the settings, to the requester alone, right
/// after their `ack`.
pub(crate) async fn get(context: &Context, caller: Caller) -> Result<(), ErrorCode> {
    context
        .judge(caller.user_id, rights::authorize_preview_settings)
        .await?;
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
    let judge = rights::authorize_preview_settings;
    let changed = context
        .run_if(caller.user_id, judge, move |store| {
            let domains = DomainLists {
                allowed: canonical(wanted.allowed_domains)?,
                blocked: canonical(wanted.blocked_domains)?,
            };
            let state = wanted.state;
            store.atomically(|store| {
                let before = store.preview_settings()?;
                store.set_preview_state(state)?;
                store.set_preview_domains(&domains)?;
                Ok::<_, ErrorCode>(before.state() != state)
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
        crate::direct::publish_features(context).await?;
    }
    Ok(())
}

async fn read(context: &Context) -> Result<PreviewSettings, ErrorCode> {
    context.run(|store| store.preview_settings()).await
}

fn settings_message(settings: &PreviewSettings) -> ServerMessage {
    ServerMessage::LinkPreview(LinkPreviewEvent::LinkPreviewSettings(settings.to_wire()))
}
