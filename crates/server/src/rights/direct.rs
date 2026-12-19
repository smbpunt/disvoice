//! Rights in a conversation (F315, F316, F322, F326, F330): only its
//! participants read and write there, each from their floor; the role gives
//! nothing more, admins included; nobody opens a direct message with
//! themselves.

use disvoice_protocol::{
    ChannelAudience, ChatMessage, ConversationKind, HistoryMode, MessageId, Participant, Role,
    UserId,
};

use super::{Action, ChannelPolicy, HistoryFloor, Ownership, Place, Viewer};

/// Is the conversation in the list of a participant (F322, F325)?
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Listing {
    /// In their list: they receive what happens there.
    Shown,
    /// Hidden by them, or not appeared yet: nothing reaches them but what
    /// makes it appear again.
    Hidden,
}

/// A participant of a conversation, as stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Seat {
    /// Participant.
    pub(crate) user: UserId,
    /// Nothing at or under it is readable by them (F320).
    pub(crate) floor: HistoryFloor,
    /// In their list or not.
    pub(crate) listing: Listing,
}

/// Policy of a conversation for whoever asks: a participant reads and writes
/// there from their floor; for anyone else, admin included, it does not exist
/// (`None`, answered as an unknown identifier, F330).
pub(crate) fn policy(seat: Option<Seat>) -> Option<ChannelPolicy> {
    seat.map(seat_policy)
}

/// Policy of a conversation for the participant of this seat.
pub(crate) fn seat_policy(seat: Seat) -> ChannelPolicy {
    ChannelPolicy {
        audience: ChannelAudience::Everyone,
        history: HistoryMode::SinceJoin,
        place: Place::Conversation(seat.floor),
    }
}

/// `message` of the conversation as the participant of `seat` reads it: a
/// quoted message under their floor is `unavailable` (F213, F320). Neither
/// their role nor their floor on the server counts there.
pub(crate) fn message_for(seat: Seat, message: ChatMessage) -> ChatMessage {
    let anyone = Viewer::new(Role::Member, HistoryFloor::default());
    super::message_for(anyone, seat_policy(seat), message)
}

/// May a participant do this in a conversation? Their role never counts
/// (F316, F326): each edits and deletes their own messages only, any
/// participant pins and sends files, nobody clears a reaction for everyone
/// nor mentions everyone. Nothing but the chat happens there (F315).
pub(crate) fn is_allowed(action: Action) -> bool {
    match action {
        Action::Chat(_)
        | Action::EditMessage(Ownership::Own)
        | Action::DeleteMessage(Ownership::Own)
        | Action::Pin
        | Action::SendFiles(_) => true,
        Action::EditMessage(Ownership::Others)
        | Action::DeleteMessage(Ownership::Others)
        | Action::ClearReaction
        | Action::MentionEveryone
        | Action::UseVoice(_)
        | Action::ManageChannels
        | Action::Moderate
        | Action::ManageRoles
        | Action::ManageServer
        | Action::ManageConfig
        | Action::GuestChat
        | Action::ModerateVoice(_)
        | Action::Share(_)
        | Action::StopShare(_)
        | Action::ManageStorage
        | Action::ManageGifs
        | Action::EditProfile(_)
        | Action::ModerateProfile => false,
    }
}

/// Does this participant receive an event of the conversation: about
/// message `about`, or about the conversation itself (`None`)? Only if it is
/// in their list and the message is above their floor (F320, F325).
pub(crate) fn receives(seat: Seat, about: Option<MessageId>) -> bool {
    seat.listing == Listing::Shown && about.is_none_or(|id| seat.floor.admits(id))
}

/// The participants as a reader from `floor` sees them: a reading (`seen`)
/// of a message under their floor is not shown, like the message (F320,
/// F328).
pub(crate) fn seen_from(
    floor: HistoryFloor,
    mut participants: Vec<Participant>,
) -> Vec<Participant> {
    for participant in &mut participants {
        participant.seen = participant.seen.filter(|id| floor.admits(*id));
    }
    participants
}

/// Can `user` read message `id` of the conversation whose participants are
/// `seats` (F116: only them are mentioned)?
fn can_read(seats: &[Seat], user: UserId, id: MessageId) -> bool {
    seats
        .iter()
        .any(|seat| seat.user == user && seat.floor.admits(id))
}

/// Can `user`, seen as `viewer`, read message `id` of a place set by
/// `policy` (F112, F116)? In a channel, from their role and floor; in a
/// conversation whose participants are `seats`, only as one of them, from
/// their floor there.
pub(crate) fn can_read_in(
    policy: ChannelPolicy,
    seats: &[Seat],
    (user, viewer): (UserId, Viewer),
    id: MessageId,
) -> bool {
    match policy.place {
        Place::Layout => super::can_read_message(viewer, policy, id),
        Place::Conversation(_) => can_read(seats, user, id),
    }
}

/// May `caller` open a direct message with `target`? Never with themselves
/// (F315, `invalid_state`).
pub(crate) fn can_open_direct(caller: UserId, target: UserId) -> bool {
    caller != target
}

/// What a participant asks to do to a conversation as a group (F318, F319).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum GroupAction {
    /// Add a member.
    Add,
    /// Remove this participant.
    Remove(UserId),
    /// Rename the group, or remove its name.
    Rename,
    /// Leave the group.
    Leave,
}

/// Why a group action is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum GroupRefusal {
    /// Not a group to manage: answered as an unknown identifier.
    NotFound,
    /// Not its manager (F318).
    Forbidden,
    /// Leaving a direct message (F319), or removing oneself.
    InvalidState,
}

/// May participant `caller` do `action` in a conversation of `kind`
/// managed by `manager`? Only the manager adds, removes and renames, and
/// never removes themselves (they leave); everyone leaves a group, nobody
/// leaves a direct message (it is hidden instead, F325). The role gives
/// nothing (F326).
pub(crate) fn authorize_group(
    caller: UserId,
    (kind, manager): (ConversationKind, Option<UserId>),
    action: GroupAction,
) -> Result<(), GroupRefusal> {
    match (kind, action) {
        (ConversationKind::Direct, GroupAction::Leave) => Err(GroupRefusal::InvalidState),
        (ConversationKind::Direct, GroupAction::Add)
        | (ConversationKind::Direct, GroupAction::Remove(_))
        | (ConversationKind::Direct, GroupAction::Rename) => Err(GroupRefusal::NotFound),
        (ConversationKind::Group, GroupAction::Leave) => Ok(()),
        (ConversationKind::Group, GroupAction::Add)
        | (ConversationKind::Group, GroupAction::Remove(_))
        | (ConversationKind::Group, GroupAction::Rename)
            if manager != Some(caller) =>
        {
            Err(GroupRefusal::Forbidden)
        }
        (ConversationKind::Group, GroupAction::Remove(target)) if target == caller => {
            Err(GroupRefusal::InvalidState)
        }
        (ConversationKind::Group, GroupAction::Add)
        | (ConversationKind::Group, GroupAction::Remove(_))
        | (ConversationKind::Group, GroupAction::Rename) => Ok(()),
    }
}

/// May `creator` start a group with `invitees`? Never with themselves in
/// the list, which the protocol cannot check (F318: an invalid frame).
pub(crate) fn can_create_group(creator: UserId, invitees: &[UserId]) -> bool {
    !invitees.contains(&creator)
}

#[cfg(test)]
mod tests {
    use disvoice_protocol::{ErrorCode, FilePolicy};

    use super::*;
    use crate::rights::{Denied, authorize_in};

    fn user(id: u64) -> UserId {
        UserId::new(id).unwrap()
    }

    fn id(value: u64) -> MessageId {
        MessageId::new(value).unwrap()
    }

    fn seat(user_id: u64, floor: u64, listing: Listing) -> Seat {
        Seat {
            user: user(user_id),
            floor: HistoryFloor::new(floor),
            listing,
        }
    }

    /// F330: a participant reaches the conversation from their floor; a
    /// non-participant, admin or not, does not reach it at all.
    #[test]
    fn only_participants_reach_a_conversation() {
        let policy = policy(Some(seat(1, 4, Listing::Hidden))).unwrap();
        assert_eq!(policy.place, Place::Conversation(HistoryFloor::new(4)));
        for role in [Role::Member, Role::Admin] {
            let viewer = crate::rights::Viewer::new(role, HistoryFloor::new(0));
            assert!(!crate::rights::can_read_message(viewer, policy, id(4)));
            assert!(crate::rights::can_read_message(viewer, policy, id(5)));
        }
        assert_eq!(super::policy(None), None);
        // The global floor of the user does not count: a direct message is
        // read from its own floor.
        let late = crate::rights::Viewer::new(Role::Member, HistoryFloor::new(100));
        let direct = super::policy(Some(seat(1, 0, Listing::Shown))).unwrap();
        assert!(crate::rights::can_read_message(late, direct, id(1)));
    }

    /// F316, F326: an admin participant has no more right than a member;
    /// every participant pins and sends files.
    #[test]
    fn the_role_gives_nothing_in_a_conversation() {
        let policy = policy(Some(seat(1, 0, Listing::Shown))).unwrap();
        for role in [Role::Member, Role::Admin] {
            let refused = |action| {
                matches!(authorize_in(role, policy, action),
                    Err(denied @ Denied { .. }) if ErrorCode::from(denied) == ErrorCode::Forbidden)
            };
            assert!(refused(Action::DeleteMessage(Ownership::Others)));
            assert!(refused(Action::EditMessage(Ownership::Others)));
            assert!(refused(Action::ClearReaction));
            assert!(refused(Action::MentionEveryone));
            assert!(authorize_in(role, policy, Action::DeleteMessage(Ownership::Own)).is_ok());
            assert!(authorize_in(role, policy, Action::Pin).is_ok());
            let files = Action::SendFiles(FilePolicy::Nobody);
            assert!(authorize_in(role, policy, files).is_ok());
            assert!(authorize_in(role, policy, Action::Chat(policy)).is_ok());
        }
        // In a channel, the role still decides.
        let channel = ChannelPolicy::default();
        assert!(authorize_in(Role::Admin, channel, Action::Pin).is_ok());
        assert!(authorize_in(Role::Member, channel, Action::Pin).is_err());
    }

    /// F322, F325: hidden participants receive nothing; a participant
    /// receives only what is above their floor (F320).
    #[test]
    fn hidden_participants_and_old_messages_reach_nobody() {
        assert!(receives(seat(1, 0, Listing::Shown), None));
        assert!(receives(seat(1, 3, Listing::Shown), Some(id(4))));
        assert!(!receives(seat(1, 3, Listing::Shown), Some(id(3))));
        assert!(!receives(seat(1, 0, Listing::Hidden), Some(id(4))));
        assert!(!receives(seat(1, 0, Listing::Hidden), None));
        let seats = [seat(1, 0, Listing::Hidden), seat(2, 5, Listing::Shown)];
        assert!(can_read(&seats, user(1), id(1)));
        assert!(!can_read(&seats, user(2), id(5)));
        assert!(can_read(&seats, user(2), id(6)));
        assert!(!can_read(&seats, user(3), id(6)));
    }

    /// F315: nobody writes to themselves.
    #[test]
    fn nobody_opens_a_direct_message_with_themselves() {
        assert!(can_open_direct(user(1), user(2)));
        assert!(!can_open_direct(user(1), user(1)));
        assert!(can_create_group(user(1), &[user(2), user(3)]));
        assert!(!can_create_group(user(1), &[user(2), user(1)]));
    }

    /// F318, F319: only the manager adds, removes and renames; everyone
    /// leaves a group; a direct message is neither managed nor left.
    #[test]
    fn only_the_manager_manages_a_group() {
        let group = (ConversationKind::Group, Some(user(1)));
        let actions = [
            GroupAction::Add,
            GroupAction::Remove(user(2)),
            GroupAction::Rename,
        ];
        for action in actions {
            assert_eq!(authorize_group(user(1), group, action), Ok(()));
            let refused = authorize_group(user(2), group, action);
            assert_eq!(refused, Err(GroupRefusal::Forbidden), "{action:?}");
        }
        for caller in [user(1), user(2)] {
            assert_eq!(authorize_group(caller, group, GroupAction::Leave), Ok(()));
        }
        let oneself = authorize_group(user(1), group, GroupAction::Remove(user(1)));
        assert_eq!(oneself, Err(GroupRefusal::InvalidState));
        let direct = (ConversationKind::Direct, None);
        for action in actions {
            let refused = authorize_group(user(1), direct, action);
            assert_eq!(refused, Err(GroupRefusal::NotFound), "{action:?}");
        }
        let leave = authorize_group(user(1), direct, GroupAction::Leave);
        assert_eq!(leave, Err(GroupRefusal::InvalidState));
    }

    /// F320, F328: a reading under the floor of the reader is not shown.
    #[test]
    fn a_reading_under_the_floor_is_not_shown() {
        let participant = |seen: Option<u64>| Participant {
            user_id: user(1),
            nickname: disvoice_protocol::Nickname::new("alice").unwrap(),
            avatar: None,
            joined_at: disvoice_protocol::Timestamp(0),
            seen: seen.map(id),
        };
        let all = vec![
            participant(Some(4)),
            participant(Some(5)),
            participant(None),
        ];
        let seen: Vec<Option<MessageId>> = seen_from(HistoryFloor::new(4), all)
            .into_iter()
            .map(|participant| participant.seen)
            .collect();
        assert_eq!(seen, [None, Some(id(5)), None]);
    }
}
