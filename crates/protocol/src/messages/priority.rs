//! Messages added by protocol 11: priority speaker (F429 to F441). The
//! state of a priority speaker travels only here: neither the snapshot, nor
//! `VoiceState`, nor `voice_joined`, which go to all those who see the
//! channel, carry it (F440).

use serde::{Deserialize, Serialize};

use crate::types::ids::{ChannelId, UserId};
use crate::types::priority::{PriorityAttenuation, PriorityState};

/// Message of the server of protocol 11, tagged by the `type` field;
/// carried by `ServerMessage::Priority`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum PriorityEvent {
    /// An admin starts or stops speaking with priority (F440), sent only to
    /// the sessions present in this voice channel; also sent to a session
    /// that arrives there, for each ongoing priority speaker.
    PrioritySpeakerChanged {
        /// Admin.
        user_id: UserId,
        /// Voice channel where they speak.
        channel_id: ChannelId,
        /// New state.
        state: PriorityState,
    },
    /// The attenuation of the server changed (F438), sent to everyone.
    PriorityAttenuationChanged {
        /// New attenuation.
        percent: PriorityAttenuation,
    },
}

/// Request of protocol 11, tagged by the `type` field; carried by
/// `ClientMessage::Priority`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum PriorityRequest {
    /// Starts or stops speaking with priority in one's voice channel
    /// (admins, F429).
    SetPrioritySpeaker {
        /// Requested state.
        state: PriorityState,
    },
    /// Sets the attenuation of the server (admins, F438).
    SetPriorityAttenuation {
        /// New attenuation.
        percent: PriorityAttenuation,
    },
}
