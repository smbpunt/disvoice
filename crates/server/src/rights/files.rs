//! Rights on files (F232, F233, F236): who sends files in a channel, whose
//! upload a session may write or attach, and who downloads a file. Reading a
//! file is the rule "can read its message", reused, never rewritten.

use disvoice_protocol::{ChannelAction, ChannelId, MessageId, UserId};

use super::{ChannelPolicy, Denied, Viewer, authorize_chat, authorize_in, can_read_message};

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
/// see it (otherwise the channel does not exist for them, F74), then its list
/// must name them (F236, F604, `files_not_allowed`). In a conversation, every
/// participant sends files (F317).
pub(crate) fn authorize_files(
    viewer: Viewer,
    channel: ChannelId,
    policy: ChannelPolicy,
) -> Result<(), Denied> {
    authorize_chat(viewer, channel, policy)?;
    authorize_in(
        viewer.powers,
        policy,
        policy.action(ChannelAction::SendFiles),
    )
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
    use disvoice_protocol::{ErrorCode, HistoryMode};

    use super::*;
    use crate::channel_settings::fixtures::lists;
    use crate::rights::channel_fixtures::{open_policy, policy_with, reserved_policy};
    use crate::rights::fixtures::{EVERYONE, MEMBER, Rank, powers};
    use crate::rights::{HistoryFloor, Powers};

    fn channel() -> ChannelId {
        ChannelId::new(3).unwrap()
    }

    fn viewer(powers: Powers) -> Viewer {
        Viewer::new(powers)
    }

    /// F236, F604: the list of the channel, whose own can be empty.
    #[test]
    fn the_list_of_the_channel_names_who_sends_files() {
        let sending = |roles| policy_with(lists(&[(ChannelAction::SendFiles, roles)]));
        for (roles, allowed) in [
            (&[EVERYONE][..], [true, true, true]),
            (&[MEMBER], [false, true, true]),
            (&[], [false, false, true]),
        ] {
            let ranks = [Rank::Visitor, Rank::Member, Rank::Admin];
            let results = ranks.map(|rank| {
                authorize_files(viewer(powers(rank)), channel(), sending(roles))
                    .map_err(ErrorCode::from)
            });
            let expected = allowed.map(|allowed| {
                let refused = ErrorCode::FilesNotAllowed;
                allowed.then_some(()).ok_or(refused)
            });
            assert_eq!(results, expected, "{roles:?}");
        }
    }

    /// A hidden channel does not exist for a member, whatever its list.
    #[test]
    fn a_hidden_channel_is_not_found_before_its_list_of_files() {
        let hidden = reserved_policy(HistoryMode::Full);
        let member = viewer(Powers::member());
        let denied = authorize_files(member, channel(), hidden).unwrap_err();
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
    /// files as to their messages, and the access (F608).
    #[test]
    fn a_file_is_readable_like_its_message() {
        let floor = Some(HistoryFloor::new(10));
        let since = open_policy(HistoryMode::SinceJoin).reached(floor);
        let old = MessageId::new(10).unwrap();
        let new = MessageId::new(11).unwrap();
        assert!(!can_read_file(viewer(Powers::member()), since, old));
        assert!(can_read_file(viewer(Powers::member()), since, new));
        let lost = since.reached(None);
        assert!(!can_read_file(viewer(Powers::member()), lost, new));
        let reserved = reserved_policy(HistoryMode::Full).reached(floor);
        assert!(!can_read_file(viewer(Powers::member()), reserved, new));
        assert!(can_read_file(viewer(Powers::admin()), reserved, new));
        let guest = Viewer {
            guest: Some(channel()),
            ..viewer(Powers::member())
        };
        assert!(!can_read_file(guest, reserved, new));
    }
}
