//! Messages du serveur qui concernent le transport vocal.

use disvoice_protocol::{
    IceCandidateLine, MediaId, MediaSession, ServerMessage, SessionDescription, UserId,
};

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
    /// Extrait la signalisation de la session vocale d'un message ; `None`
    /// pour les autres, dont la session « écran » (chaîne de partage, T27).
    pub(crate) fn from_message(message: &ServerMessage) -> Option<Self> {
        match message {
            ServerMessage::SdpAnswer {
                session: MediaSession::Voice,
                sdp,
            } => Some(Self::Answer(sdp.clone())),
            ServerMessage::SdpOffer {
                session: MediaSession::Voice,
                sdp,
            } => Some(Self::Offer(sdp.clone())),
            ServerMessage::VoiceTrack { user_id, mid } => Some(Self::Track(*user_id, mid.clone())),
            ServerMessage::IceCandidate {
                session: MediaSession::Voice,
                candidate,
            } => Some(Self::Candidate(candidate.clone())),
            ServerMessage::SdpAnswer {
                session: MediaSession::Screen,
                ..
            }
            | ServerMessage::SdpOffer {
                session: MediaSession::Screen,
                ..
            }
            | ServerMessage::IceCandidate {
                session: MediaSession::Screen,
                ..
            }
            | ServerMessage::Hello { .. }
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
            | ServerMessage::SelfVoiceChanged { .. }
            | ServerMessage::SpeakingChanged { .. }
            | ServerMessage::MessageCreated { .. }
            | ServerMessage::MessageEdited { .. }
            | ServerMessage::MessageDeleted { .. }
            | ServerMessage::History { .. }
            | ServerMessage::ReactionChanged { .. }
            | ServerMessage::ReactionCleared { .. }
            | ServerMessage::Reactors { .. }
            | ServerMessage::MessagePinned { .. }
            | ServerMessage::MessageUnpinned { .. }
            | ServerMessage::Pins { .. }
            | ServerMessage::SearchResults { .. }
            | ServerMessage::Config { .. }
            | ServerMessage::ConfigPlan { .. }
            | ServerMessage::ConfigApplied { .. }
            | ServerMessage::ServerMuteChanged { .. }
            | ServerMessage::VoiceMoved { .. }
            | ServerMessage::ShareStarted { .. }
            | ServerMessage::ShareStopped { .. }
            | ServerMessage::ShareBitrateChanged { .. } => None,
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
        let screen = ServerMessage::SdpAnswer {
            session: MediaSession::Screen,
            sdp: SessionDescription::new("v=0").unwrap(),
        };
        assert_eq!(VoiceSignal::from_message(&screen), None);
    }
}
