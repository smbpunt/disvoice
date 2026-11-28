//! Messages du serveur qui concernent le transport vocal.

use disvoice_protocol::{IceCandidateLine, MediaId, ServerMessage, SessionDescription, UserId};

/// Signalisation WebRTC reçue du serveur.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum VoiceSignal {
    /// Réponse à l'offre du client.
    Answer(SessionDescription),
    /// Renégociation à l'initiative du serveur.
    Offer(SessionDescription),
    /// La piste `mid` porte la voix de cet utilisateur.
    Track(UserId, MediaId),
    /// Candidat ICE du serveur.
    Candidate(IceCandidateLine),
}

impl VoiceSignal {
    /// Extrait la signalisation vocale d'un message ; `None` pour les autres.
    pub(crate) fn from_message(message: &ServerMessage) -> Option<Self> {
        match message {
            ServerMessage::SdpAnswer { sdp } => Some(Self::Answer(sdp.clone())),
            ServerMessage::SdpOffer { sdp } => Some(Self::Offer(sdp.clone())),
            ServerMessage::VoiceTrack { user_id, mid } => Some(Self::Track(*user_id, mid.clone())),
            ServerMessage::IceCandidate { candidate } => Some(Self::Candidate(candidate.clone())),
            ServerMessage::Hello { .. }
            | ServerMessage::Welcome { .. }
            | ServerMessage::Ack { .. }
            | ServerMessage::Error { .. }
            | ServerMessage::Disconnected { .. }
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
            | ServerMessage::ConfigApplied { .. } => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_webrtc_signaling_is_extracted() {
        let user_id = UserId::new(3).unwrap();
        let mid = MediaId::new("1").unwrap();
        let track = ServerMessage::VoiceTrack {
            user_id,
            mid: mid.clone(),
        };
        assert_eq!(
            VoiceSignal::from_message(&track),
            Some(VoiceSignal::Track(user_id, mid))
        );
        let gone = ServerMessage::UserDisconnected { user_id };
        assert_eq!(VoiceSignal::from_message(&gone), None);
    }
}
