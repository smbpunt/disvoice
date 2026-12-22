//! Rights on link previews (F428): reading a preview and its pictures is
//! the rule "can read its message", reused, never rewritten; removing it
//! is for its author, or for an admin who can read the message, in a
//! conversation he takes part in too (F395, the only exception to F316);
//! the settings are for the admins (F399).

use disvoice_protocol::{FeatureState, MessageId, Role};

use super::{Action, ChannelPolicy, Denied, Ownership, Viewer, authorize, can_read_message};

/// May `viewer` read the preview of `message`, and download its pictures,
/// in a channel set by `policy`, while the previews of the server are in
/// `state`? Exactly when the previews are enabled and they can read the
/// message, at the moment of the request.
pub(crate) fn can_read_preview(
    state: FeatureState,
    viewer: Viewer,
    policy: ChannelPolicy,
    message: MessageId,
) -> bool {
    match state {
        FeatureState::Enabled => can_read_message(viewer, policy, message),
        FeatureState::Disabled => false,
    }
}

/// Authorizes a caller of this role to remove the preview of a message
/// that is `ownership` for them, once it is known that they read it: a
/// message that they cannot read does not exist for them (`not_found`,
/// F330), and is refused before. The role counts in a channel as in a
/// conversation: an admin participant removes the preview of another
/// participant (F395); a member never removes that of another.
pub(crate) fn authorize_preview_removal(role: Role, ownership: Ownership) -> Result<(), Denied> {
    authorize(role, Action::RemovePreview(ownership))
}

/// Authorizes a caller of this role to read and change the settings of the
/// link previews (F398, F399): admins only.
pub(crate) fn authorize_preview_settings(role: Role) -> Result<(), Denied> {
    authorize(role, Action::ManagePreviews)
}

/// Does a session of this role receive `link_preview_settings` after each
/// change (F398)? The admins only.
pub(crate) fn sees_preview_settings(role: Role) -> bool {
    authorize_preview_settings(role).is_ok()
}

#[cfg(test)]
mod tests {
    use disvoice_protocol::{ChannelAudience, ErrorCode, HistoryMode};

    use super::*;
    use crate::rights::{HistoryFloor, Place};

    fn policy(audience: ChannelAudience, history: HistoryMode) -> ChannelPolicy {
        ChannelPolicy {
            audience,
            history,
            place: Place::Layout,
        }
    }

    fn message(id: u64) -> MessageId {
        MessageId::new(id).unwrap()
    }

    /// F428: the preview of a message is read by those who read the
    /// message: reserved channel, history "since arrival"; nobody while the
    /// previews are disabled.
    #[test]
    fn a_preview_is_read_by_the_readers_of_its_message() {
        let member = Viewer::new(Role::Member, HistoryFloor::new(10));
        let admin = Viewer::new(Role::Admin, HistoryFloor::new(10));
        let open = policy(ChannelAudience::Everyone, HistoryMode::Full);
        let reserved = policy(ChannelAudience::Admins, HistoryMode::Full);
        let since_arrival = policy(ChannelAudience::Everyone, HistoryMode::SinceJoin);
        let on = FeatureState::Enabled;
        assert!(can_read_preview(on, member, open, message(5)));
        assert!(!can_read_preview(on, member, reserved, message(50)));
        assert!(can_read_preview(on, admin, reserved, message(50)));
        assert!(!can_read_preview(on, member, since_arrival, message(5)));
        assert!(can_read_preview(on, member, since_arrival, message(11)));
        let off = FeatureState::Disabled;
        assert!(!can_read_preview(off, admin, open, message(50)));
    }

    /// F394, F395: the author removes the preview of their message, an
    /// admin that of anyone; a member is refused (`forbidden`).
    #[test]
    fn the_author_or_an_admin_removes_a_preview() {
        assert!(authorize_preview_removal(Role::Member, Ownership::Own).is_ok());
        assert!(authorize_preview_removal(Role::Admin, Ownership::Own).is_ok());
        assert!(authorize_preview_removal(Role::Admin, Ownership::Others).is_ok());
        let denied = authorize_preview_removal(Role::Member, Ownership::Others).unwrap_err();
        assert_eq!(ErrorCode::from(denied), ErrorCode::Forbidden);
    }

    /// F399: only the admins read, change and hear the settings.
    #[test]
    fn only_admins_manage_the_settings() {
        assert!(authorize_preview_settings(Role::Admin).is_ok());
        let denied = authorize_preview_settings(Role::Member).unwrap_err();
        assert_eq!(ErrorCode::from(denied), ErrorCode::Forbidden);
        assert!(sees_preview_settings(Role::Admin));
        assert!(!sees_preview_settings(Role::Member));
    }
}
