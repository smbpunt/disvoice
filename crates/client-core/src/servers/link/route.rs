//! Sorting of server messages for an established connection: end of
//! session, response to a request, WebRTC signalling or event.

use disvoice_protocol::{
    DirectEvent, DisconnectReason, ErrorCode, MediaSession, MemberEvent, PlaybackEvent,
    ProfileEvent, RequestId, ServerMessage, ThemeEvent, UploadId,
};

/// What a server message asks of the connection.
pub(super) enum Route {
    /// End of session announced by the server.
    Disconnected(DisconnectReason),
    /// Response to a request (if it is ours).
    Answer(RequestId, Result<(), ErrorCode>),
    /// Upload granted to a `begin_upload` (if it is ours).
    UploadReady(RequestId, UploadId),
    /// Answer to its sender alone, carrying the `request_id` of the
    /// request (if it is ours).
    Reply(RequestId),
    /// WebRTC signalling, for the voice session.
    Signal,
    /// Server event, for the state and the manager (including the
    /// `screen` session signalling, held by the application).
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
        ServerMessage::UploadReady {
            request_id,
            upload_id,
        } => Route::UploadReady(*request_id, *upload_id),
        ServerMessage::Storage(report) => Route::Reply(report.request_id),
        ServerMessage::CleanupPlan(report) | ServerMessage::CleanupApplied(report) => {
            Route::Reply(report.request_id)
        }
        ServerMessage::Gifs(page) => Route::Reply(page.request_id),
        ServerMessage::Profile(ProfileEvent::Profile { request_id, .. })
        | ServerMessage::Direct(
            DirectEvent::Conversation { request_id, .. }
            | DirectEvent::Conversations { request_id, .. }
            | DirectEvent::BlockedUsers { request_id, .. }
            | DirectEvent::Members { request_id, .. },
        )
        | ServerMessage::Theme(ThemeEvent::ServerTheme { request_id, .. })
        // Long after the `ack`, once YouTube answered.
        | ServerMessage::Playback(
            PlaybackEvent::PlaybackQueued { request_id, .. }
            | PlaybackEvent::PlaybackFailed { request_id, .. }
            | PlaybackEvent::PlaybackSearchResults { request_id, .. },
        )
        | ServerMessage::Members(
            MemberEvent::OfflineMembers { request_id, .. } | MemberEvent::Bans { request_id, .. },
        ) => Route::Reply(*request_id),
        ServerMessage::Error {
            request_id: None, ..
        }
        | ServerMessage::Hello { .. }
        | ServerMessage::Welcome { .. }
        | ServerMessage::UserConnected { .. }
        | ServerMessage::UserDisconnected { .. }
        | ServerMessage::Roles(_)
        | ServerMessage::ServerRenamed { .. }
        | ServerMessage::ServerAccessChanged { .. }
        | ServerMessage::Settings(_)
        | ServerMessage::LayoutChanged { .. }
        | ServerMessage::ViewRefreshed { .. }
        | ServerMessage::VoiceJoined { .. }
        | ServerMessage::VoiceLeft { .. }
        | ServerMessage::SelfVoiceChanged { .. }
        | ServerMessage::SpeechRightChanged { .. }
        | ServerMessage::SpeakingChanged { .. }
        | ServerMessage::MessageCreated { .. }
        | ServerMessage::MessageEdited { .. }
        | ServerMessage::MessageDeleted { .. }
        | ServerMessage::History(_)
        // Protocol 5 broadcasts, like `message_edited`.
        | ServerMessage::ReactionChanged { .. }
        | ServerMessage::ReactionCleared { .. }
        | ServerMessage::MessagePinned { .. }
        | ServerMessage::MessageUnpinned { .. }
        // Responses sent before the `ack`, like `history` and `config`.
        | ServerMessage::Reactors { .. }
        | ServerMessage::Pins { .. }
        | ServerMessage::SearchResults { .. }
        | ServerMessage::Config(_)
        // Protocol 6 broadcasts.
        | ServerMessage::FileLimitsChanged { .. }
        | ServerMessage::GifLibraryChanged { .. }
        | ServerMessage::HistoryReset { .. }
        | ServerMessage::StorageAlert { .. }
        // Protocol 8 broadcasts.
        | ServerMessage::Profile(
            ProfileEvent::NicknameChanged { .. }
            | ProfileEvent::StatusChanged { .. }
            | ProfileEvent::ProfileChanged { .. }
            | ProfileEvent::ProfileModerated { .. }
            | ProfileEvent::AvatarChanged { .. }
            | ProfileEvent::ProfileFeaturesChanged { .. }
            | ProfileEvent::MemberCountChanged { .. },
        )
        // Protocol 9 broadcasts.
        | ServerMessage::Direct(
            DirectEvent::ConversationOpened { .. }
            | DirectEvent::ConversationUpdated(_)
            | DirectEvent::ConversationClosed { .. }
            | DirectEvent::Typing { .. }
            | DirectEvent::ReadReceipt { .. }
            | DirectEvent::ServerPhotoChanged { .. }
            | DirectEvent::ServerFeaturesChanged { .. },
        )
        // Protocol 10 broadcasts; `link_preview_settings` also answers
        // `get_link_preview_settings`, after its `ack`.
        | ServerMessage::LinkPreview(_)
        // Protocol 11 broadcasts.
        | ServerMessage::Priority(_)
        // Protocol 12: broadcasts, and what the server tells to a sender
        // or a viewer about their videos.
        | ServerMessage::Video(_)
        // Protocol 13 broadcast.
        | ServerMessage::Theme(ThemeEvent::ServerThemeChanged { .. })
        // Protocol 14 broadcasts.
        | ServerMessage::Playback(
            PlaybackEvent::PlaybackChanged { .. }
            | PlaybackEvent::PlaybackQueueChanged { .. }
            | PlaybackEvent::PlaybackStopped { .. }
            | PlaybackEvent::PlaybackStatus { .. },
        )
        // Protocol 16 broadcast.
        | ServerMessage::Members(MemberEvent::MembersChanged)
        | ServerMessage::ServerMuteChanged { .. }
        | ServerMessage::VoiceMoved { .. }
        | ServerMessage::ShareStarted { .. }
        | ServerMessage::ShareStopped { .. } => Route::Event,
    }
}

#[cfg(test)]
mod tests {
    use disvoice_protocol::{
        HistoryState, MemberCount, PlaybackFailure, SessionDescription, ThemeEvent,
    };

    use super::*;

    /// The `screen` session signalling goes to the application;
    /// the voice one stays with the connection.
    #[test]
    fn screen_signalling_goes_to_the_application() {
        let answer = |session| ServerMessage::SdpAnswer {
            session,
            sdp: SessionDescription::new("v=0".to_owned()).unwrap(),
        };
        assert!(matches!(route(&answer(MediaSession::Voice)), Route::Signal));
        assert!(matches!(route(&answer(MediaSession::Screen)), Route::Event));
    }

    /// F519, F520: what a launch became goes back to it.
    #[test]
    fn what_a_launch_became_answers_it() {
        let failed = ServerMessage::Playback(PlaybackEvent::PlaybackFailed {
            request_id: RequestId(7),
            reason: PlaybackFailure::Live,
        });
        assert!(matches!(route(&failed), Route::Reply(RequestId(7))));
    }

    /// F506: the theme asked for goes back to its request, its change to
    /// everyone.
    #[test]
    fn a_theme_answers_its_request_and_its_change_is_an_event() {
        let answer = ServerMessage::Theme(ThemeEvent::ServerTheme {
            request_id: RequestId(4),
            theme: None,
        });
        assert!(matches!(route(&answer), Route::Reply(RequestId(4))));
        let change = ServerMessage::Theme(ThemeEvent::ServerThemeChanged { theme: None });
        assert!(matches!(route(&change), Route::Event));
    }

    /// F584: a page of bans goes back to its request, the announcement to
    /// everyone.
    #[test]
    fn a_page_answers_its_request_and_its_change_is_an_event() {
        let answer = ServerMessage::Members(MemberEvent::Bans {
            request_id: RequestId(4),
            bans: Default::default(),
            total: MemberCount::new(0).unwrap(),
            state: HistoryState::Complete,
        });
        assert!(matches!(route(&answer), Route::Reply(RequestId(4))));
        let change = ServerMessage::Members(MemberEvent::MembersChanged);
        assert!(matches!(route(&change), Route::Event));
    }
}
