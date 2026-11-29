//! Tri des messages du serveur pour une connexion établie : fin de
//! session, réponse à une requête, signalisation WebRTC ou événement.

use disvoice_protocol::{DisconnectReason, ErrorCode, RequestId, ServerMessage};

/// Ce qu'un message du serveur demande à la connexion.
pub(super) enum Route {
    /// Fin de session annoncée par le serveur.
    Disconnected(DisconnectReason),
    /// Réponse à une requête (si elle est à nous).
    Answer(RequestId, Result<(), ErrorCode>),
    /// Signalisation WebRTC, pour la session vocale.
    Signal,
    /// Événement du serveur, pour l'état et le gestionnaire.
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
        ServerMessage::SdpOffer { .. }
        | ServerMessage::SdpAnswer { .. }
        | ServerMessage::IceCandidate { .. }
        | ServerMessage::VoiceTrack { .. } => Route::Signal,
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
        | ServerMessage::SpeakingChanged { .. }
        | ServerMessage::MessageCreated { .. }
        | ServerMessage::MessageEdited { .. }
        | ServerMessage::MessageDeleted { .. }
        | ServerMessage::History { .. }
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
