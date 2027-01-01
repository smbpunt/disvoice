//! Rights on link previews (F428): reading a preview and its pictures is
//! the rule "can read its message", reused, never rewritten; removing it
//! is `authorize_on_message`, like deleting the message (F395, F600); the
//! settings are for the admins (F399).

use disvoice_protocol::{FeatureState, MessageId};

use super::{Action, ChannelPolicy, Denied, Powers, Viewer, authorize, can_read_message};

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

/// Authorizes someone to read and change the settings of the
/// link previews (F398, F399): admins only.
pub(crate) fn authorize_preview_settings(powers: Powers) -> Result<(), Denied> {
    authorize(powers, Action::ManagePreviews)
}

/// Does a session receive `link_preview_settings` after each
/// change (F398)? The admins only.
pub(crate) fn sees_preview_settings(powers: Powers) -> bool {
    authorize_preview_settings(powers).is_ok()
}

#[cfg(test)]
mod tests {
    use disvoice_protocol::{ErrorCode, HistoryMode};

    use super::*;
    use crate::rights::HistoryFloor;
    use crate::rights::channel_fixtures::{open_policy, reserved_policy};

    fn message(id: u64) -> MessageId {
        MessageId::new(id).unwrap()
    }

    /// F428: the preview of a message is read by those who read the
    /// message: reserved channel, history "since arrival"; nobody while the
    /// previews are disabled.
    #[test]
    fn a_preview_is_read_by_the_readers_of_its_message() {
        let member = Viewer::new(Powers::member());
        let admin = Viewer::new(Powers::admin());
        let floor = Some(HistoryFloor::new(10));
        let open = open_policy(HistoryMode::Full).reached(floor);
        let reserved = reserved_policy(HistoryMode::Full).reached(floor);
        let since_arrival = open_policy(HistoryMode::SinceJoin).reached(floor);
        let on = FeatureState::Enabled;
        assert!(can_read_preview(on, member, open, message(5)));
        assert!(!can_read_preview(on, member, reserved, message(50)));
        assert!(can_read_preview(on, admin, reserved, message(50)));
        assert!(!can_read_preview(on, member, since_arrival, message(5)));
        assert!(can_read_preview(on, member, since_arrival, message(11)));
        // Without an access, nobody (F608).
        assert!(!can_read_preview(
            on,
            admin,
            open.reached(None),
            message(50)
        ));
        let off = FeatureState::Disabled;
        assert!(!can_read_preview(off, admin, open, message(50)));
    }

    /// F399: only the admins read, change and hear the settings.
    #[test]
    fn only_admins_manage_the_settings() {
        assert!(authorize_preview_settings(Powers::admin()).is_ok());
        let denied = authorize_preview_settings(Powers::member()).unwrap_err();
        assert_eq!(ErrorCode::from(denied), ErrorCode::Forbidden);
        assert!(sees_preview_settings(Powers::admin()));
        assert!(!sees_preview_settings(Powers::member()));
    }
}
