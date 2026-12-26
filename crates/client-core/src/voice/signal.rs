//! Server messages that concern voice transport.

use disvoice_protocol::{
    IceCandidateLine, MediaId, MediaSession, ServerMessage, SessionDescription, TrackSource, UserId,
};

/// WebRTC signalling received from the server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum VoiceSignal {
    /// Answer to the client's offer.
    Answer(SessionDescription),
    /// Renegotiation initiated by the server.
    Offer(SessionDescription),
    /// The `mid` track carries this user's voice.
    Track(UserId, MediaId),
    /// ICE candidate from the server.
    Candidate(IceCandidateLine),
}

impl VoiceSignal {
    /// Extracts the voice session signalling from a message; `None`
    /// for the others, including the "screen" session (share chain, T27).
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
            ServerMessage::VoiceTrack {
                source: TrackSource::Member { user_id },
                mid,
            } => Some(Self::Track(*user_id, mid.clone())),
            ServerMessage::IceCandidate {
                session: MediaSession::Voice,
                candidate,
            } => Some(Self::Candidate(candidate.clone())),
            // Music of the channel (F544): not heard yet (T224).
            ServerMessage::VoiceTrack {
                source: TrackSource::Music,
                ..
            }
            | ServerMessage::SdpAnswer {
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
            | ServerMessage::Config(_)
            // Protocol 6 (files, GIFs, storage): not followed yet.
            | ServerMessage::UploadReady { .. }
            | ServerMessage::Gifs { .. }
            | ServerMessage::FileLimitsChanged { .. }
            | ServerMessage::GifLibraryChanged { .. }
            | ServerMessage::Storage { .. }
            | ServerMessage::CleanupPlan { .. }
            | ServerMessage::CleanupApplied { .. }
            | ServerMessage::HistoryReset { .. }
            | ServerMessage::StorageAlert { .. }
            // Protocol 8 (profile): not followed yet (T103 to T114).
            | ServerMessage::Profile(_)
            // Protocol 9 (direct messages): not followed yet.
            | ServerMessage::Direct(_)
            // Protocol 10 (link previews): nothing to do with voice.
            | ServerMessage::LinkPreview(_)
            // Protocol 11 (priority speaker): followed by the server state.
            | ServerMessage::Priority(_)
            // Protocol 14 (music and videos): not followed yet (T206).
            | ServerMessage::Playback(_)
            // Protocol 13 (theme of the server): nothing to do with voice.
            | ServerMessage::Theme(_)
            | ServerMessage::ServerMuteChanged { .. }
            | ServerMessage::VoiceMoved { .. }
            | ServerMessage::ShareStarted { .. }
            | ServerMessage::ShareStopped { .. }
            | ServerMessage::Video(_) => None,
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
            source: TrackSource::Member { user_id },
            mid: mid.clone(),
        };
        assert_eq!(
            VoiceSignal::from_message(&track),
            Some(VoiceSignal::Track(user_id, mid))
        );
        let music = ServerMessage::VoiceTrack {
            source: TrackSource::Music,
            mid: MediaId::new("2").unwrap(),
        };
        assert_eq!(VoiceSignal::from_message(&music), None);
        let gone = ServerMessage::UserDisconnected { user_id };
        assert_eq!(VoiceSignal::from_message(&gone), None);
        let screen = ServerMessage::SdpAnswer {
            session: MediaSession::Screen,
            sdp: SessionDescription::new("v=0").unwrap(),
        };
        assert_eq!(VoiceSignal::from_message(&screen), None);
    }
}
