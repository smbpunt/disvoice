//! Rights on the picture of the server (F361, F362, F365, F366): an admin
//! changes or removes it, a member never; while the server disables it,
//! nobody changes it, nobody is shown it and it is not served. Its state
//! is independent of that of the profile pictures, both ways.

use disvoice_protocol::{AvatarId, ErrorCode, FeatureState};

use super::{Action, Denied, Powers, authorize};

/// The picture of the server is disabled by the server (F366).
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("server picture disabled")]
pub(crate) struct ServerPhotoDisabled;

impl From<ServerPhotoDisabled> for ErrorCode {
    fn from(_: ServerPhotoDisabled) -> Self {
        ErrorCode::ServerPhotoDisabled
    }
}

/// Authorizes a change of the picture of the server (F361, F362): admins
/// only, like the name of the server.
pub(crate) fn authorize_server_photo(powers: Powers) -> Result<(), Denied> {
    authorize(powers, Action::ManageServer)
}

/// The picture of the server may change only while the server enables it
/// (F366), admins included.
pub(crate) fn require_server_photo(state: FeatureState) -> Result<(), ServerPhotoDisabled> {
    match state {
        FeatureState::Enabled => Ok(()),
        FeatureState::Disabled => Err(ServerPhotoDisabled),
    }
}

/// The picture of the server as every session is shown it, in `welcome`
/// and `server_photo_changed`, and as `GET /avatars/` serves it (F365,
/// F366): the stored one while enabled, none while disabled. The token was
/// checked before.
pub(crate) fn shown_server_photo(
    state: FeatureState,
    stored: Option<AvatarId>,
) -> Option<AvatarId> {
    match state {
        FeatureState::Enabled => stored,
        FeatureState::Disabled => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_admin_changes_the_picture_of_the_server() {
        assert_eq!(authorize_server_photo(Powers::admin()), Ok(()));
        assert_eq!(
            authorize_server_photo(Powers::member()).map_err(ErrorCode::from),
            Err(ErrorCode::Forbidden)
        );
    }

    #[test]
    fn a_disabled_picture_is_neither_changed_nor_shown() {
        assert_eq!(require_server_photo(FeatureState::Enabled), Ok(()));
        assert_eq!(
            require_server_photo(FeatureState::Disabled).map_err(ErrorCode::from),
            Err(ErrorCode::ServerPhotoDisabled)
        );
        let id = AvatarId::new("a".repeat(32)).unwrap();
        assert_eq!(
            shown_server_photo(FeatureState::Enabled, Some(id.clone())),
            Some(id.clone())
        );
        assert_eq!(shown_server_photo(FeatureState::Disabled, Some(id)), None);
        assert_eq!(shown_server_photo(FeatureState::Enabled, None), None);
    }
}
