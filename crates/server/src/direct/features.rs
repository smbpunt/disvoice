//! Direct messages and groups switched on or off by the configuration file
//! (F340, F367): written with the other settings, applied live, announced
//! to every session by `server_features_changed`. Disabling erases nothing.
//! Their retention (`keep`, F368) is written here too; the retention pass
//! applies it.

use disvoice_protocol::{DirectEvent, ErrorCode, Retention, ServerFeatures, ServerMessage};

use crate::hub::Scope;
use crate::net::{Context, internal};
use crate::server_info::{DirectFeatures, SettingsStore};
use crate::storage::StoreError;

/// Writing of section `[direct_messages]`.
pub(crate) trait DirectFeaturesWriter {
    /// Stores the switches.
    fn set_direct_features(&mut self, features: DirectFeatures) -> Result<(), StoreError>;
    /// Stores how long the direct messages are kept (F368).
    fn set_direct_keep(&mut self, keep: Retention) -> Result<(), StoreError>;
}

/// `server_features_changed` to every session after a switch changed (direct
/// messages, groups, picture of the server, link previews, music and
/// videos), or once the music program comes or goes. The message carries them all: they are read again in the turn of
/// the announcements, for two switches changed at the same time not to leave
/// the clients on the older reading.
pub(crate) async fn publish_features(context: &Context) -> Result<(), ErrorCode> {
    let send = async |features| {
        let message = ServerMessage::Direct(DirectEvent::ServerFeaturesChanged { features });
        let sent = context.hub.broadcast(Scope::Everyone, message);
        sent.await.map_err(internal)
    };
    context.announcements.in_turn(current(context), send).await
}

/// Switches stored now.
async fn current(context: &Context) -> Result<ServerFeatures, ErrorCode> {
    let settings = context
        .database
        .call(|store| store.server_settings())
        .await
        .map_err(internal)?
        .map_err(internal)?;
    Ok(settings.features(context.music.presence()))
}
