//! Rights on files (F232, F233, F236): who sends files in a channel, whose
//! upload a session may write or attach, and who downloads a file. Reading a
//! file is the rule "can read its message", reused, never rewritten.

use disvoice_protocol::{ChannelId, FilePolicy, MessageId, UserId};

use super::{
    Action, ChannelPolicy, Denied, Viewer, authorize, authorize_in, can_read_message, chat_action,
};

/// One WebSocket session: its user and its number in the registry. An
/// upload belongs to the session that asked for it, not to the user.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SessionKey {
    /// User of the session.
    pub(crate) user: UserId,
    /// Number of the session in the registry.
    pub(crate) serial: u64,
}

/// Authorizes `viewer` to send files in `channel`: they must be able to
/// write there (otherwise the channel does not exist for them, F74), then
/// the file setting of the channel must name them (F236,
/// `files_not_allowed`). In a conversation, every participant sends files
/// whatever the setting (F317).
pub(crate) fn authorize_files(
    viewer: Viewer,
    channel: ChannelId,
    policy: ChannelPolicy,
    files: FilePolicy,
) -> Result<(), Denied> {
    authorize(viewer.powers, chat_action(viewer, channel, policy))?;
    authorize_in(viewer.powers, policy, Action::SendFiles(files))
}

/// May `caller` write the bytes of an upload, cancel it or attach it to a
/// message? Only the session that asked for it (F233): another session of
/// the same user is a stranger to it.
pub(crate) fn can_use_upload(caller: SessionKey, owner: SessionKey) -> bool {
    caller == owner
}

/// May `viewer` download a file of `message`, in a channel set by
/// `policy` (F232)? Exactly when they can read the message, at the moment
/// of the request.
pub(crate) fn can_read_file(viewer: Viewer, policy: ChannelPolicy, message: MessageId) -> bool {
    can_read_message(viewer, policy, message)
}

#[cfg(test)]
mod tests {
    use disvoice_protocol::{ChannelAudience, ErrorCode, HistoryMode};

    use super::*;
    use crate::rights::{HistoryFloor, Powers};

    fn channel() -> ChannelId {
        ChannelId::new(3).unwrap()
    }

    fn policy(audience: ChannelAudience, history: HistoryMode) -> ChannelPolicy {
        ChannelPolicy {
            audience,
            history,
            place: crate::rights::Place::Layout,
        }
    }

    fn viewer(powers: Powers) -> Viewer {
        Viewer::new(powers, HistoryFloor::new(10))
    }

    /// F236: everyone / admins / nobody, admins included in "nobody".
    #[test]
    fn the_file_setting_decides_by_role() {
        let open = policy(ChannelAudience::Everyone, HistoryMode::Full);
        let cases = [
            (FilePolicy::Everyone, Powers::member(), true),
            (FilePolicy::Everyone, Powers::admin(), true),
            (FilePolicy::Admins, Powers::member(), false),
            (FilePolicy::Admins, Powers::admin(), true),
            (FilePolicy::Nobody, Powers::member(), false),
            (FilePolicy::Nobody, Powers::admin(), false),
        ];
        for (files, role, allowed) in cases {
            let result = authorize_files(viewer(role), channel(), open, files);
            assert_eq!(result.is_ok(), allowed, "{files:?} {role:?}");
            if let Err(denied) = result {
                assert_eq!(ErrorCode::from(denied), ErrorCode::FilesNotAllowed);
            }
        }
    }

    /// A hidden channel does not exist for a member, whatever its setting.
    #[test]
    fn a_reserved_channel_is_not_found_before_its_file_setting() {
        let reserved = policy(ChannelAudience::Admins, HistoryMode::Full);
        let denied = authorize_files(
            viewer(Powers::member()),
            channel(),
            reserved,
            FilePolicy::Everyone,
        )
        .unwrap_err();
        assert_eq!(ErrorCode::from(denied), ErrorCode::NotFound);
    }

    #[test]
    fn an_upload_belongs_to_its_session_only() {
        let user = UserId::new(1).unwrap();
        let owner = SessionKey { user, serial: 4 };
        assert!(can_use_upload(owner, owner));
        assert!(!can_use_upload(SessionKey { user, serial: 5 }, owner));
        let other = SessionKey {
            user: UserId::new(2).unwrap(),
            serial: 4,
        };
        assert!(!can_use_upload(other, owner));
    }

    /// F232: the floor of "since arrival" and the reserved channels apply to
    /// files as to their messages.
    #[test]
    fn a_file_is_readable_like_its_message() {
        let since = policy(ChannelAudience::Everyone, HistoryMode::SinceJoin);
        let old = MessageId::new(10).unwrap();
        let new = MessageId::new(11).unwrap();
        assert!(!can_read_file(viewer(Powers::member()), since, old));
        assert!(can_read_file(viewer(Powers::member()), since, new));
        let reserved = policy(ChannelAudience::Admins, HistoryMode::Full);
        assert!(!can_read_file(viewer(Powers::member()), reserved, new));
        assert!(can_read_file(viewer(Powers::admin()), reserved, new));
        let guest = Viewer {
            guest: Some(channel()),
            ..viewer(Powers::member())
        };
        assert!(!can_read_file(guest, reserved, new));
    }
}
