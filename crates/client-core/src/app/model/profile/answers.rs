//! Answers of the server to the "Profile" tab: my profile read, each part
//! accepted or refused (F305, F376). A refusal is said in the tab, or in the
//! banner once the tab is closed.

use disvoice_protocol::{ErrorCode, ProfileEvent, ServerMessage};

use super::super::super::command::Command;
use super::super::super::panels::profile::{Next, PartState, ProfilePart, Reading};
use super::super::super::states::ServerStates;
use super::super::AppModel;
use super::shown;
use crate::app::model::transfers::sending::cancel_upload;
use crate::i18n::{ConnectionText, Lang, ProfileLabel, ProfileText, TransferWhy, Translated};
use crate::servers::{RequestError, ServerId};

impl AppModel {
    /// My profile read on `server` for the ticket `ticket`: taken if the
    /// tab still shows it and waits for this one.
    pub(crate) fn my_profile_arrived(
        &mut self,
        server: ServerId,
        ticket: u64,
        result: Result<ServerMessage, RequestError>,
    ) -> Vec<Command> {
        let Some(mine) = shown(&mut self.panel, server).filter(|mine| mine.ticket == ticket) else {
            return Vec::new();
        };
        match result {
            Ok(ServerMessage::Profile(ProfileEvent::Profile { profile, .. })) => {
                mine.loaded(profile, &mut self.revisions);
            }
            Ok(other) => {
                tracing::warn!("unexpected answer to fetch_profile: {other:?}");
                mine.reading = Reading::Failed(request_text(&RequestError::Interrupted, self.zone));
            }
            // Even after a first reading: what it holds may be outdated.
            Err(error) => {
                tracing::info!("my profile not read: {error}");
                mine.reading = Reading::Failed(request_text(&error, self.zone));
            }
        }
        Vec::new()
    }

    /// `ack` or refusal of a saved part, matched to the value sent; what
    /// was saved meanwhile is sent now (F376).
    pub(crate) fn profile_answered(
        &mut self,
        server: ServerId,
        part: ProfilePart,
        result: Result<(), RequestError>,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let mut commands = Vec::new();
        if part == ProfilePart::Photo {
            let upload = self.photo_ended(server);
            // Still waiting on the server, counted in its quota.
            if let (Err(error), Some(upload)) = (&result, upload)
                && !upload_gone(error)
            {
                commands.push(cancel_upload(server, upload));
            }
        }
        let next = match (shown(&mut self.panel, server), &result) {
            (Some(mine), Ok(())) => {
                if part == ProfilePart::RemovePhoto
                    && let Some(profile) = mine.read_mut()
                {
                    profile.avatar = None;
                }
                mine.accepted(part)
            }
            (Some(mine), Err(_)) => mine.rejected(part, &mut self.revisions),
            (None, _) => Next::Keep,
        };
        let state = match (next, result) {
            (Next::Again, _) => {
                commands.extend(self.save_again(part, states));
                return commands;
            }
            (Next::Saved, _) => PartState::Saved(self.storage.clock.now()),
            (Next::Idle, _) => PartState::Idle,
            (Next::Keep, Ok(())) => return commands,
            (Next::Keep, Err(error)) => PartState::Failed(request_text(&error, self.zone)),
        };
        self.part_answered(server, part, state);
        commands
    }

    /// Says how a part ended: in the tab if it shows this server,
    /// otherwise a refusal in the banner.
    pub(super) fn part_answered(&mut self, server: ServerId, part: ProfilePart, state: PartState) {
        let mine = shown(&mut self.panel, server).filter(|mine| mine.shows(part));
        match mine {
            Some(mine) => *mine.parts.get_mut(part) = state,
            // The tab closed, shows another server, or no longer draws the
            // part (disabled meanwhile): a refusal goes to the banner.
            None => {
                if let PartState::Failed(why) = state {
                    self.say(move |lang| ProfileText::NotSaved(why.text(lang).to_owned()));
                }
            }
        }
    }
}

/// A refusal of the server in the words of the profile: those the
/// profile expects said in full, the others as the connection says them.
pub(crate) fn request_text(
    error: &RequestError,
    zone: crate::app::time::TimeZoneChoice,
) -> Translated {
    let error = error.clone();
    Translated::new(move |lang| match &error {
        RequestError::Rejected(code) => code_text(code, lang)
            .unwrap_or_else(|| ConnectionText::Request(error.clone(), zone).text(lang)),
        other => ConnectionText::Request(other.clone(), zone).text(lang),
    })
}

/// Why the upload of my picture failed (`None`: the server never granted
/// it).
pub(crate) fn transfer_text(why: Option<TransferWhy>) -> Translated {
    Translated::new(move |lang| match &why {
        Some(TransferWhy::Refused(code)) => {
            code_text(code, lang).unwrap_or_else(|| TransferWhy::Refused(code.clone()).text(lang))
        }
        Some(other) => other.text(lang),
        None => ProfileLabel::UploadIncomplete.text(lang).to_owned(),
    })
}

/// Sentence of a refusal the profile expects (F278, F298, F302, F305).
fn code_text(code: &ErrorCode, lang: Lang) -> Option<String> {
    let label = match code {
        ErrorCode::NicknameTaken => return Some(ProfileText::NicknameTaken.text(lang)),
        // The sentence of F259, its full stop back (same in both languages).
        ErrorCode::StorageQuotaReached { .. } => {
            return Some(TransferWhy::Refused(code.clone()).text(lang) + ".");
        }
        ErrorCode::ProfilePartDisabled => ProfileLabel::PartDisabled,
        ErrorCode::AvatarTooLarge { .. } => ProfileLabel::AvatarTooLarge,
        ErrorCode::NotAnImage => ProfileLabel::ServerNotAnImage,
        ErrorCode::UnknownUpload => ProfileLabel::UploadExpired,
        ErrorCode::UploadIncomplete => ProfileLabel::UploadIncomplete,
        ErrorCode::NotFound => ProfileLabel::NoPhoto,
        ErrorCode::UnsupportedVersion { .. }
        | ErrorCode::MalformedMessage
        | ErrorCode::UnsupportedRequest
        | ErrorCode::AuthRequired
        | ErrorCode::AlreadyAuthenticated
        | ErrorCode::AuthenticationFailed
        | ErrorCode::WrongPassword
        | ErrorCode::PasswordRequired
        | ErrorCode::Banned { .. }
        | ErrorCode::ServerFull
        | ErrorCode::TooManyAttempts { .. }
        | ErrorCode::HandshakeTimeout
        | ErrorCode::Forbidden
        | ErrorCode::InvalidState
        | ErrorCode::RoleCycle
        | ErrorCode::ChannelWouldOpen
        | ErrorCode::ConfirmationRequired { .. }
        | ErrorCode::HoldsHiddenChannel
        | ErrorCode::ChannelWouldBeHidden
        | ErrorCode::InvalidAdminToken
        | ErrorCode::ShareLimitReached
        | ErrorCode::WebcamLimitReached
        | ErrorCode::InvalidConfig { .. }
        | ErrorCode::ConfigConflict { .. }
        | ErrorCode::DeletionsNotAllowed
        | ErrorCode::ConfigTooLarge
        | ErrorCode::ReactionLimitReached
        | ErrorCode::PinLimitReached
        | ErrorCode::FilesNotAllowed
        | ErrorCode::FileTooLarge { .. }
        | ErrorCode::TooManyUploads
        | ErrorCode::GifLibraryDisabled
        | ErrorCode::NotAGif
        | ErrorCode::TotalQuotaLocked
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
        | ErrorCode::Internal
        | ErrorCode::Unknown => return None,
    };
    Some(label.text(lang).to_owned())
}

/// After this refusal of `set_avatar`, the upload no longer exists on the
/// server: nothing to cancel.
pub(crate) fn upload_gone(error: &RequestError) -> bool {
    matches!(
        error,
        RequestError::Rejected(ErrorCode::NotAnImage | ErrorCode::UnknownUpload)
    )
}
