//! Requêtes vocales hors signalisation WebRTC : quitter le canal vocal et
//! annoncer le début ou la fin de parole (F25). Rejoindre un canal passe
//! par [`crate::VoiceSession::join`].

use disvoice_protocol::{ClientMessage, SpeakingState};

use crate::connection::{Connection, ConnectionError};

impl Connection {
    /// Quitte le canal vocal courant ; la session WebRTC est à fermer par
    /// [`crate::VoiceSession::close`].
    pub async fn leave_voice(&mut self) -> Result<(), ConnectionError> {
        self.request(ClientMessage::LeaveVoice).await
    }

    /// Annonce le début ou la fin de parole, détectée par la chaîne audio
    /// ([`crate::AudioEngine::speaking`]) ; refusé hors d'un canal vocal.
    pub async fn set_speaking(&mut self, state: SpeakingState) -> Result<(), ConnectionError> {
        self.request(ClientMessage::SetSpeaking { state }).await
    }
}
