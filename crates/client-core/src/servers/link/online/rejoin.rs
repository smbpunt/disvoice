//! Session vocale rouverte ou abandonnée : déplacement par un admin (F110)
//! et refus de `join_voice`.

use disvoice_protocol::{ChannelId, ErrorCode};

use super::Online;
use crate::connection::ConnectionError;
use crate::servers::events::VoiceStatus;
use crate::servers::link::voice::{LiveSession, VoiceLeg};
use crate::voice::VoiceSession;

impl Online<'_> {
    /// Un admin nous a déplacés (F110) : le serveur ferme notre session et
    /// annonce ensuite notre départ, qui n'est pas une sortie du vocal. On
    /// rouvre une session dans le nouveau canal, sans `join_voice`.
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
                tracing::warn!("ouverture de la session vocale impossible : {error}");
                self.voice_lost().await;
            }
        }
        Ok(())
    }

    /// `join_voice` refusé : abandon si le canal n'est plus rejoignable,
    /// nouvel essai plus tard sinon.
    pub(super) async fn join_refused(&mut self, channel: ChannelId, error: ErrorCode) {
        if self.leg.channel() != Some(channel) {
            return;
        }
        match error {
            // Passager : nouvel essai après une attente.
            ErrorCode::Internal => self.voice_lost().await,
            // Canal supprimé, devenu texte, droits… : abandon.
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
            | ErrorCode::PinLimitReached => {
                self.link.desired_voice = None;
                self.leg.replace(VoiceLeg::Idle).await;
                self.emit_voice(VoiceStatus::Refused(channel, error));
            }
        }
    }
}
