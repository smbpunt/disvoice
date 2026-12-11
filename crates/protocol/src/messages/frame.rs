//! Frame sent by the client.

use serde::{Deserialize, Serialize};

use crate::messages::client::ClientMessage;
use crate::types::values::RequestId;

/// Frame sent by the client: a request number and the message.
///
/// In JSON, the message fields are flattened next to `request_id`:
/// `{"request_id":1,"type":"leave_voice"}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClientFrame {
    /// Number chosen by the client, returned in the error if any.
    pub request_id: RequestId,
    /// The message proper.
    #[serde(flatten)]
    pub message: ClientMessage,
}
