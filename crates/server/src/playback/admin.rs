//! Music and videos switched on or off by an admin (F542), and what the
//! admins are told of them (F546): after any change, by a client, by the
//! configuration or by the music program, `server_features_changed` goes to
//! everyone if music or videos start or stop being possible, and
//! `playback_status` to the admins.

use disvoice_protocol::{ErrorCode, FeatureState, PlaybackEvent, ServerMessage};

use super::settings::{CompanionKey, PlaybackSettings, PlaybackSettingsWriter};
use crate::hub::Scope;
use crate::music::Kept;
use crate::net::dispatch::Caller;
use crate::net::{Context, internal};
use crate::rights::playback::authorize_playback_settings;
use crate::server_info::SettingsStore;
use crate::storage::StoreError;

/// `set_playback_enabled`: stores, then tells everyone. The state already
/// set changes nothing and tells nobody.
pub(super) async fn set_enabled(
    context: &Context,
    caller: Caller,
    state: FeatureState,
) -> Result<(), ErrorCode> {
    let changed = context
        .run_if(caller.user_id, authorize_playback_settings, move |store| {
            if store.server_settings()?.playback.state == state {
                return Ok::<_, StoreError>(false);
            }
            store.set_playback_state(state)?;
            Ok(true)
        })
        .await?;
    if changed {
        publish(context, Switch::Moved).await?;
    }
    Ok(())
}

/// `get_playback_status`: `playback_status` to the requester alone, right
/// after their `ack`.
pub(super) async fn get_status(context: &Context, caller: Caller) -> Result<(), ErrorCode> {
    context
        .judge(caller.user_id, authorize_playback_settings)
        .await?;
    let send = async |settings| {
        let sent = context
            .hub
            .send_to(caller.user_id, status(context, settings));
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
/// admins. Switched off, everything that plays has stopped already, with the
/// rights published by the write (F542). First of all, a music
/// program whose key is no longer declared is disconnected (F545).
pub(crate) async fn publish(context: &Context, switch: Switch) -> Result<(), ErrorCode> {
    let turn = &context.announcements;
    let sort = async |declared| Ok(context.music.keep_only(declared));
    let kept = turn.in_turn(declared_key(context), sort).await?;
    match (switch, kept) {
        (Switch::Moved, _) | (Switch::Unmoved, Kept::SentAway) => {
            crate::direct::publish_features(context).await?;
        }
        (Switch::Unmoved, Kept::Unchanged) => {}
    }
    publish_status(context).await
}

/// What changed about the music program.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ProgramChange {
    /// It came or left: music is possible, or no longer.
    Presence,
    /// Its health or its version.
    State,
}

/// Tells a change of the music program: to everyone if music becomes possible
/// or stops being so, and to the admins.
pub(crate) async fn publish_program(
    context: &Context,
    change: ProgramChange,
) -> Result<(), ErrorCode> {
    match change {
        ProgramChange::Presence => crate::direct::publish_features(context).await?,
        ProgramChange::State => {}
    }
    publish_status(context).await
}

/// `playback_status` to the admins, read in the turn of the announcements.
async fn publish_status(context: &Context) -> Result<(), ErrorCode> {
    let send = async |settings| {
        let sent = context
            .hub
            .broadcast(Scope::PlaybackStatus, status(context, settings));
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

/// Key of the music program declared now, if there is one (F545).
pub(crate) async fn declared_key(context: &Context) -> Result<Option<CompanionKey>, ErrorCode> {
    Ok(current(context).await?.companion_key)
}

/// `playback_status`, the music program being as it is now.
fn status(context: &Context, settings: PlaybackSettings) -> ServerMessage {
    ServerMessage::Playback(PlaybackEvent::PlaybackStatus {
        state: settings.state,
        companion: context.music.state(settings.companion_key),
    })
}
