//! Voice requests outside WebRTC signalling: leaving the voice channel and
//! announcing the start or end of speech (F25). Joining a channel goes
//! through [`crate::VoiceSession::join`].

use disvoice_protocol::{ClientMessage, SpeakingState};

use crate::connection::{Connection, ConnectionError};

impl Connection {
    /// Leaves the current voice channel; the WebRTC session is to be closed by
    /// [`crate::VoiceSession::close`].
    pub async fn leave_voice(&mut self) -> Result<(), ConnectionError> {
        self.request(ClientMessage::LeaveVoice).await
    }

    /// Announces the start or end of speech, detected by the audio chain
    /// ([`crate::AudioEngine::speaking`]); refused when not in a voice channel.
    pub async fn set_speaking(&mut self, state: SpeakingState) -> Result<(), ConnectionError> {
        self.request(ClientMessage::SetSpeaking { state }).await
    }
}
