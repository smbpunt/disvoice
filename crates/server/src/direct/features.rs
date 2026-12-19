//! Direct messages and groups switched on or off by the configuration file
//! (F340, F367): written with the other settings, applied live, announced
//! to every session by `server_features_changed`. Disabling erases nothing.

use disvoice_protocol::{DirectEvent, ErrorCode, ServerMessage};

use crate::hub::Scope;
use crate::net::{Context, internal};
use crate::server_info::DirectFeatures;
use crate::storage::StoreError;

/// Writing of the switches of section `[direct_messages]`.
pub(crate) trait DirectFeaturesWriter {
    /// Stores the switches.
    fn set_direct_features(&mut self, features: DirectFeatures) -> Result<(), StoreError>;
}

/// `server_features_changed` to every session: the switches changed.
pub(crate) async fn publish_features(
    context: &Context,
    features: DirectFeatures,
) -> Result<(), ErrorCode> {
    let features = features.server_features();
    let message = ServerMessage::Direct(DirectEvent::ServerFeaturesChanged { features });
    context
        .hub
        .broadcast(Scope::Everyone, message)
        .await
        .map_err(internal)
}
