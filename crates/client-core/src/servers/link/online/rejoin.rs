//! Voice session opened, reopened or given up: `join_voice` and its
//! refusal, session lost, move by an admin (F110).

use disvoice_protocol::{ChannelId, ClientMessage, ErrorCode};
use tokio::time::Instant;

use super::Online;
use super::pending::Pending;
use crate::connection::ConnectionError;
use crate::servers::events::VoiceStatus;
use crate::servers::link::voice::{LiveSession, VoiceLeg, is_unreachable, lost_status};
use crate::voice::VoiceSession;

impl Online<'_> {
    /// Voice session lost while the connection is alive: the wanted channel
    /// will be rejoined after an increasing wait.
    pub(super) async fn voice_lost(&mut self) {
        let Some(channel) = self.link.desired_voice else {
            self.leg.replace(VoiceLeg::Idle).await;
            return;
        };
        self.voice_attempt += 1;
        let jitter = self.link.shared.jitter.sample();
        let delay =
            self.link
                .shared
                .reconnect
                .delay(self.voice_attempt, jitter, std::time::Duration::ZERO);
        let until = Instant::now() + delay;
        self.leg.replace(VoiceLeg::Waiting { channel, until }).await;
        self.emit_voice(lost_status(channel, self.voice_attempt));
    }

    /// Joins `channel` with a new WebRTC session.
    pub(super) async fn join(&mut self, channel: ChannelId) -> Result<(), ConnectionError> {
        self.leg.replace(VoiceLeg::Idle).await;
        let local_ip = match self.connection.local_addr() {
            Ok(local) => local.ip(),
            Err(_) => return Err(ConnectionError::Closed),
        };
        let (session, offer) = match VoiceSession::start(local_ip).await {
            Ok(started) => started,
            Err(error) => {
                tracing::warn!("cannot open the voice session: {error}");
                self.voice_lost().await;
                return Ok(());
            }
        };
        self.seat.will_move();
        // Microphone and headset chosen (F140); a change between now and arrival
        // in the channel is caught up by `announce_self_voice`.
        let self_voice = self.chosen_self_voice();
        let join = self
            .connection
            .send(ClientMessage::JoinVoice {
                channel_id: channel,
                self_voice,
            })
            .await?;
        self.pending.insert(join, Pending::Join(channel));
        self.open_leg(channel, session);
        self.send_signal(offer).await?;
        // Audio unreachable: the message stays displayed during the attempts.
        if !is_unreachable(self.voice_attempt) {
            self.emit_voice(VoiceStatus::Joining(channel));
        }
        Ok(())
    }

    fn open_leg(&mut self, channel: ChannelId, session: VoiceSession) {
        #[cfg(test)]
        self.link.shared.probe.follow(&session);
        self.leg = VoiceLeg::Live(LiveSession::new(channel, session));
    }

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
                self.open_leg(channel, session);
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
            | ErrorCode::RoleCycle
            | ErrorCode::ChannelWouldOpen
            | ErrorCode::ConfirmationRequired { .. }
            | ErrorCode::HoldsHiddenChannel
            | ErrorCode::ChannelWouldBeHidden
            | ErrorCode::Forbidden
            | ErrorCode::UnsupportedVersion { .. }
            | ErrorCode::MalformedMessage
            | ErrorCode::UnsupportedRequest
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
            | ErrorCode::WebcamLimitReached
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
            | ErrorCode::InvalidTheme
            | ErrorCode::BackgroundTooLarge
            | ErrorCode::TotalQuotaLocked
            | ErrorCode::Unknown => {
                self.link.desired_voice = None;
                self.leg.replace(VoiceLeg::Idle).await;
                self.emit_voice(VoiceStatus::Refused(channel, error));
            }
        }
    }
}
