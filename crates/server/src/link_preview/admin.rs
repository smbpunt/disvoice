//! The settings of the link previews from a client (F398, F399):
//! `get_link_preview_settings` and `set_link_preview_settings`, for the
//! admins (`rights`). After every change, by a client or by the
//! configuration file, the admins receive `link_preview_settings`, and
//! everyone `server_features_changed` when the state changed. Disabling
//! erases nothing; a new list applies to the next loads only.

use disvoice_protocol::{
    Edit, ErrorCode, LinkPreviewEvent, LinkPreviewSettingsEdit, PreviewDomains, ServerMessage,
};

use super::domains::is_canonical;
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

/// `set_link_preview_settings`: changes the settings that the request holds;
/// those already set change nothing and tell nobody. A domain that is not in
/// the form the server keeps is refused (`malformed_message`, like a domain
/// that the protocol refuses), nothing changed.
pub(crate) async fn set(
    context: &Context,
    caller: Caller,
    edit: LinkPreviewSettingsEdit,
) -> Result<(), ErrorCode> {
    let judge = rights::authorize_preview_settings;
    let changed = context
        .run_if(caller.user_id, judge, move |store| {
            check_form(&edit.allowed_domains)?;
            check_form(&edit.blocked_domains)?;
            store.atomically(|store| {
                let before = store.preview_settings()?;
                let after = PreviewSettings::from_wire(edit.applied_to(before.to_wire()));
                if after == before {
                    return Ok::<_, ErrorCode>(None);
                }
                store.set_preview_state(after.state())?;
                store.set_preview_domains(after.domains())?;
                let state_changed = after.state() != before.state();
                Ok(Some((after, state_changed)))
            })
        })
        .await?;
    match changed {
        Some((written, state_changed)) => publish(context, Some(written), state_changed).await,
        None => Ok(()),
    }
}

/// Refuses a list of a request if one of its domains is not in the form the
/// server keeps.
fn check_form(list: &Edit<PreviewDomains>) -> Result<(), ErrorCode> {
    match list {
        Edit::To(domains) if !domains.as_slice().iter().all(is_canonical) => {
            Err(ErrorCode::MalformedMessage)
        }
        Edit::To(_) | Edit::Unchanged => Ok(()),
    }
}

/// Tells a change of the settings: `link_preview_settings` to the admins,
/// and `server_features_changed` to everyone if `state_changed` (F399). If they
/// cannot be read again, `written` is told rather than nothing, when known.
pub(crate) async fn publish(
    context: &Context,
    written: Option<PreviewSettings>,
    state_changed: bool,
) -> Result<(), ErrorCode> {
    let read = async {
        let stored = read(context).await;
        stored.or_else(|error| written.ok_or(error))
    };
    let send = async |settings| {
        let message = settings_message(&settings);
        let sent = context.hub.broadcast(Scope::PreviewSettings, message);
        sent.await.map_err(internal)
    };
    context.announcements.in_turn(read, send).await?;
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
