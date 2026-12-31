//! A refusal, and what the client is told of it.

use disvoice_protocol::{ErrorCode, Role};

use super::Action;

/// Action refused to someone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("action {action:?} forbidden for role {role:?}")]
pub(crate) struct Denied {
    /// Role of the user; `None`: an unknown identity, which may do nothing.
    pub(crate) role: Option<Role>,
    /// Action refused.
    pub(crate) action: Action,
}

impl From<Denied> for ErrorCode {
    /// An invisible channel does not exist for the caller: `not_found`, not
    /// `forbidden` (F74).
    fn from(denied: Denied) -> Self {
        match denied.action {
            Action::UseVoice(_) | Action::Chat(_) => ErrorCode::NotFound,
            Action::ManageChannels
            | Action::Moderate
            | Action::ManageRoles
            | Action::ManageServer
            | Action::ManageConfig
            | Action::EditMessage(_)
            | Action::DeleteMessage(_)
            | Action::GuestChat
            | Action::ModerateVoice(_)
            | Action::SendVideo(_)
            | Action::SpeakWithPriority
            | Action::StopVideo(_)
            | Action::MentionEveryone
            | Action::ClearReaction
            | Action::Pin
            | Action::ManageStorage
            | Action::ManageGifs
            | Action::EditProfile(_)
            | Action::ModerateProfile
            | Action::RemovePreview(_)
            | Action::ManagePreviews => ErrorCode::Forbidden,
            Action::SendFiles(_) => ErrorCode::FilesNotAllowed,
        }
    }
}
