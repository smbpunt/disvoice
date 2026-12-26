//! Music and videos switched on or off by an admin (F542), and what the
//! admins are told of them (F546): after any change, by a client or by the
//! configuration, `server_features_changed` goes to everyone if the switch
//! moved, and `playback_status` to the admins.

use disvoice_protocol::{CompanionState, ErrorCode, FeatureState, PlaybackEvent, ServerMessage};

use super::settings::{PlaybackSettings, PlaybackSettingsWriter};
use crate::hub::Scope;
use crate::net::dispatch::Caller;
use crate::net::{Context, internal};
use crate::rights::playback::authorize_playback_settings;
use crate::server_info::SettingsStore;
use crate::storage::StoreError;
use crate::voice::requests::current_role;

/// `set_playback_enabled`: stores, then tells everyone. The state already
/// set changes nothing and tells nobody.
pub(super) async fn set_enabled(
    context: &Context,
    caller: Caller,
    state: FeatureState,
) -> Result<(), ErrorCode> {
    // Role from the registry: a very recent demotion already counts.
    let role = current_role(context, caller).await?;
    authorize_playback_settings(role)?;
    let changed = context
        .database
        .call(move |store| {
            if store.server_settings()?.playback.state == state {
                return Ok::<_, StoreError>(false);
            }
            store.set_playback_state(state)?;
            Ok(true)
        })
        .await
        .map_err(internal)?
        .map_err(internal)?;
    if changed {
        publish(context, Switch::Moved).await?;
    }
    Ok(())
}

/// `get_playback_status`: `playback_status` to the requester alone, right
/// after their `ack`.
pub(super) async fn get_status(context: &Context, caller: Caller) -> Result<(), ErrorCode> {
    let role = current_role(context, caller).await?;
    authorize_playback_settings(role)?;
    let send = async |settings| {
        let sent = context.hub.send_to(caller.user_id, status(settings));
        sent.await.map_err(internal)
    };
    context.announcements.in_turn(current(context), send).await
}

/// Did the switch of the server move, or only the key of the music program?
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Switch {
    /// Music and videos were switched on or off.
    Moved,
    /// Only the key changed.
    Unmoved,
}

/// Tells a change of the settings, read again in the turn of the
/// announcements: the switch to everyone if it moved, the status to the
/// admins. Switched off, everything that plays stops.
pub(crate) async fn publish(context: &Context, switch: Switch) -> Result<(), ErrorCode> {
    match switch {
        Switch::Moved => {
            crate::direct::publish_features(context).await?;
            super::stop_unallowed(context).await?;
        }
        Switch::Unmoved => {}
    }
    let send = async |settings| {
        let sent = context
            .hub
            .broadcast(Scope::PlaybackStatus, status(settings));
        sent.await.map_err(internal)
    };
    context.announcements.in_turn(current(context), send).await
}

/// Settings stored now.
pub(super) async fn current(context: &Context) -> Result<PlaybackSettings, ErrorCode> {
    let settings = context
        .database
        .call(|store| store.server_settings())
        .await
        .map_err(internal)?
        .map_err(internal)?;
    Ok(settings.playback)
}

/// `playback_status`. No music program can connect yet (T220): the one
/// declared is absent.
fn status(settings: PlaybackSettings) -> ServerMessage {
    let companion = match settings.companion_key {
        Some(_) => CompanionState::Absent,
        None => CompanionState::NotConfigured,
    };
    ServerMessage::Playback(PlaybackEvent::PlaybackStatus {
        state: settings.state,
        companion,
    })
}
