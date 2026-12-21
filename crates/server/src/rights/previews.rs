//! Rights on link previews (F428): reading a preview and its pictures is
//! the rule "can read its message", reused, never rewritten. Removing a
//! preview and setting the previews come with T148.

use disvoice_protocol::{FeatureState, MessageId};

use super::{ChannelPolicy, Viewer, can_read_message};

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

#[cfg(test)]
mod tests {
    use disvoice_protocol::{ChannelAudience, HistoryMode, Role};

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
}
