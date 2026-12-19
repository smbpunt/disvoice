//! Direct messages and groups switched on or off by the configuration file
//! (F340, F367): written with the other settings, applied live, announced
//! to every session by `server_features_changed`. Disabling erases nothing.
//! Their retention (`keep`, F368) is written here too; the retention pass
//! applies it.

use disvoice_protocol::{DirectEvent, ErrorCode, Retention, ServerFeatures, ServerMessage};

use crate::hub::Scope;
use crate::net::{Context, internal};
use crate::server_info::DirectFeatures;
use crate::storage::StoreError;

/// Writing of section `[direct_messages]`.
pub(crate) trait DirectFeaturesWriter {
    /// Stores the switches.
    fn set_direct_features(&mut self, features: DirectFeatures) -> Result<(), StoreError>;
    /// Stores how long the direct messages are kept (F368).
    fn set_direct_keep(&mut self, keep: Retention) -> Result<(), StoreError>;
}

/// `server_features_changed` to every session: the switches changed (direct
/// messages, groups, picture of the server).
pub(crate) async fn publish_features(
    context: &Context,
    features: ServerFeatures,
) -> Result<(), ErrorCode> {
    let message = ServerMessage::Direct(DirectEvent::ServerFeaturesChanged { features });
    context
        .hub
        .broadcast(Scope::Everyone, message)
        .await
        .map_err(internal)
}
