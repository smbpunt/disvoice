//! Tri des messages du serveur pour une connexion établie : fin de
//! session, réponse à une requête, signalisation WebRTC ou événement.

use disvoice_protocol::{DisconnectReason, ErrorCode, MediaSession, RequestId, ServerMessage};

/// Ce qu'un message du serveur demande à la connexion.
pub(super) enum Route {
    /// Fin de session annoncée par le serveur.
    Disconnected(DisconnectReason),
    /// Réponse à une requête (si elle est à nous).
    Answer(RequestId, Result<(), ErrorCode>),
    /// Signalisation WebRTC, pour la session vocale.
    Signal,
    /// Événement du serveur, pour l'état et le gestionnaire (dont la
    /// signalisation de la session `screen`, tenue par l'application).
    Event,
}

pub(super) fn route(message: &ServerMessage) -> Route {
    match message {
        ServerMessage::Disconnected { reason } => Route::Disconnected(*reason),
        ServerMessage::Ack { request_id } => Route::Answer(*request_id, Ok(())),
        ServerMessage::Error {
            request_id: Some(request_id),
            error,
        } => Route::Answer(*request_id, Err(error.clone())),
        ServerMessage::SdpOffer { session, .. }
        | ServerMessage::SdpAnswer { session, .. }
        | ServerMessage::IceCandidate { session, .. } => match session {
            MediaSession::Voice => Route::Signal,
            MediaSession::Screen => Route::Event,
        },
        ServerMessage::VoiceTrack { .. } => Route::Signal,
        ServerMessage::Error {
            request_id: None, ..
        }
        | ServerMessage::Hello { .. }
        | ServerMessage::Welcome { .. }
        | ServerMessage::UserConnected { .. }
        | ServerMessage::UserDisconnected { .. }
        | ServerMessage::RoleChanged { .. }
        | ServerMessage::ServerRenamed { .. }
        | ServerMessage::ServerAccessChanged { .. }
        | ServerMessage::DefaultBitrateChanged { .. }
        | ServerMessage::LayoutChanged { .. }
        | ServerMessage::ViewRefreshed { .. }
        | ServerMessage::VoiceJoined { .. }
        | ServerMessage::VoiceLeft { .. }
        | ServerMessage::SelfVoiceChanged { .. }
        | ServerMessage::SpeakingChanged { .. }
        | ServerMessage::MessageCreated { .. }
        | ServerMessage::MessageEdited { .. }
        | ServerMessage::MessageDeleted { .. }
        | ServerMessage::History { .. }
        // Diffusions du protocole 5, comme `message_edited`.
        | ServerMessage::ReactionChanged { .. }
        | ServerMessage::ReactionCleared { .. }
        | ServerMessage::MessagePinned { .. }
        | ServerMessage::MessageUnpinned { .. }
        // Réponses envoyées avant l'`ack`, comme `history` et `config`.
        | ServerMessage::Reactors { .. }
        | ServerMessage::Pins { .. }
        | ServerMessage::SearchResults { .. }
        | ServerMessage::Config { .. }
        | ServerMessage::ConfigPlan { .. }
        | ServerMessage::ConfigApplied { .. }
        | ServerMessage::ServerMuteChanged { .. }
        | ServerMessage::VoiceMoved { .. }
        | ServerMessage::ShareStarted { .. }
        | ServerMessage::ShareStopped { .. }
        | ServerMessage::ShareBitrateChanged { .. } => Route::Event,
    }
}

#[cfg(test)]
mod tests {
    use disvoice_protocol::SessionDescription;

    use super::*;

    /// La signalisation de la session `screen` passe à l'application ;
    /// celle du vocal reste à la connexion.
    #[test]
    fn screen_signalling_goes_to_the_application() {
        let answer = |session| ServerMessage::SdpAnswer {
            session,
            sdp: SessionDescription::new("v=0".to_owned()).unwrap(),
        };
        assert!(matches!(route(&answer(MediaSession::Voice)), Route::Signal));
        assert!(matches!(route(&answer(MediaSession::Screen)), Route::Event));
    }
}
