//! Voice session reopened or given up: move by an admin (F110)
//! and refusal of `join_voice`.

use disvoice_protocol::{ChannelId, ErrorCode};

use super::Online;
use crate::connection::ConnectionError;
use crate::servers::events::VoiceStatus;
use crate::servers::link::voice::{LiveSession, VoiceLeg};
use crate::voice::VoiceSession;

impl Online<'_> {
    /// An admin moved us (F110): the server closes our session and
    /// then announces our departure, which is not an exit from voice. We
    /// reopen a session in the new channel, without `join_voice`.
    pub(super) async fn moved(&mut self, channel: ChannelId) -> Result<(), ConnectionError> {
        self.seat.will_move();
        self.link.desired_voice = Some(channel);
        self.voice_attempt = 0;
        self.leg.replace(VoiceLeg::Idle).await;
        let local_ip = match self.connection.local_addr() {
            Ok(local) => local.ip(),
            Err(_) => return Err(ConnectionError::Closed),
        };
        match VoiceSession::start(local_ip).await {
            Ok((session, offer)) => {
                self.leg = VoiceLeg::Live(LiveSession::new(channel, session));
                self.send_signal(offer).await?;
                self.emit_voice(VoiceStatus::Joining(channel));
            }
            Err(error) => {
                tracing::warn!("cannot open the voice session: {error}");
                self.voice_lost().await;
            }
        }
        Ok(())
    }

    /// `join_voice` refused: given up if the channel can no longer be joined,
    /// new try later otherwise.
    pub(super) async fn join_refused(&mut self, channel: ChannelId, error: ErrorCode) {
        if self.leg.channel() != Some(channel) {
            return;
        }
        match error {
            // Transient: new try after a wait.
            ErrorCode::Internal => self.voice_lost().await,
            // Channel deleted, became text, rights...: given up.
            ErrorCode::NotFound
            | ErrorCode::InvalidState
            | ErrorCode::Forbidden
            | ErrorCode::UnsupportedVersion { .. }
            | ErrorCode::MalformedMessage
            | ErrorCode::AuthRequired
            | ErrorCode::AlreadyAuthenticated
            | ErrorCode::AuthenticationFailed
            | ErrorCode::WrongPassword
            | ErrorCode::PasswordRequired
            | ErrorCode::NicknameTaken
            | ErrorCode::Banned { .. }
            | ErrorCode::ServerFull
            | ErrorCode::TooManyAttempts { .. }
            | ErrorCode::HandshakeTimeout
            | ErrorCode::InvalidAdminToken
            | ErrorCode::InvalidConfig { .. }
            | ErrorCode::ConfigConflict { .. }
            | ErrorCode::DeletionsNotAllowed
            | ErrorCode::ConfigTooLarge
            | ErrorCode::ShareLimitReached
            | ErrorCode::ReactionLimitReached
            | ErrorCode::PinLimitReached
            | ErrorCode::FilesNotAllowed
            | ErrorCode::FileTooLarge { .. }
            | ErrorCode::StorageQuotaReached { .. }
            | ErrorCode::TooManyUploads
            | ErrorCode::UnknownUpload
            | ErrorCode::UploadIncomplete
            | ErrorCode::GifLibraryDisabled
            | ErrorCode::NotAGif
            | ErrorCode::ProfilePartDisabled
            | ErrorCode::AvatarTooLarge { .. }
            | ErrorCode::NotAnImage
            | ErrorCode::DirectUnavailable
            | ErrorCode::ConversationReadOnly
            | ErrorCode::DirectMessagesDisabled
            | ErrorCode::GroupsDisabled
            | ErrorCode::ConversationFull
            | ErrorCode::ConversationLimitReached
            | ErrorCode::BlockLimitReached
            | ErrorCode::ServerPhotoDisabled
            | ErrorCode::TotalQuotaLocked => {
                self.link.desired_voice = None;
                self.leg.replace(VoiceLeg::Idle).await;
                self.emit_voice(VoiceStatus::Refused(channel, error));
            }
        }
    }
}
