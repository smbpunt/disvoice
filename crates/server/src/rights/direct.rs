//! Rights in a conversation (F315, F316, F322, F326, F330): only its
//! participants read and write there, each from their floor; the role gives
//! nothing more, admins included; nobody opens a direct message with
//! themselves. Who may write to whom (blocking, refusal, ban, switches of
//! the server, F332, F334 to F340) is decided in `access`.

mod access;

use disvoice_protocol::{
    ChannelAction, ChatMessage, ConversationKind, HistoryMode, MessageId, Participant, UserId,
};

use super::{
    Action, ChannelPolicy, Decision, HistoryFloor, Ownership, Place, Powers, Viewer, Why, WhyNot,
};

pub(crate) use access::{
    BlockRefusal, Blocks, Counterpart, DirectRefusal, Peer, Standing, Target, Use, admit,
    availability, can_block, can_find, can_reach, enabled, may_converse, seen_by, shares_activity,
    state, within_block_limit,
};

/// Is the conversation in the list of a participant (F322, F325)?
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Listing {
    /// In their list: they receive what happens there.
    Shown,
    /// Hidden by them, or a direct message not appeared yet: nothing
    /// reaches them but what makes it appear again.
    Hidden,
    /// A group without any message, for a participant other than its
    /// creator: it does not exist for them yet, every request answered as
    /// for an unknown identifier, until its first message (F322).
    Pending,
}

/// What a conversation is, as the listing of a participant depends on it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Shelf {
    /// Direct message or group.
    pub(crate) kind: ConversationKind,
    /// A message was sent there once.
    pub(crate) written: bool,
    /// Manager of a group: its creator as long as nothing is written there,
    /// since an empty group never changes hands (F319, F332).
    pub(crate) manager: Option<UserId>,
}

/// Listing of the conversation `shelf` for participant `user`, who `hidden`
/// it or for whom it has not appeared yet: a group without any message is
/// pending for all but its creator (F322); otherwise as stored (F325).
pub(crate) fn listing(user: UserId, hidden: bool, shelf: Shelf) -> Listing {
    let pending =
        shelf.kind == ConversationKind::Group && !shelf.written && shelf.manager != Some(user);
    if pending {
        Listing::Pending
    } else if hidden {
        Listing::Hidden
    } else {
        Listing::Shown
    }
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
/// there from their floor; for anyone else, admin included, or a
/// participant for whom it is still pending (F322), it does not exist
/// (`None`, answered as an unknown identifier, F330).
pub(crate) fn policy(seat: Option<Seat>) -> Option<ChannelPolicy> {
    seat.filter(|seat| seat.listing != Listing::Pending)
        .map(seat_policy)
}

/// Policy of a conversation for the participant of this seat.
pub(crate) fn seat_policy(seat: Seat) -> ChannelPolicy {
    ChannelPolicy {
        history: HistoryMode::SinceJoin,
        place: Place::Conversation(seat.floor),
        ..ChannelPolicy::default()
    }
}

/// `message` of the conversation as the participant of `seat` reads it: a
/// quoted message under their floor is `unavailable` (F213, F320). Neither
/// their roles nor their access to the channels counts there.
pub(crate) fn message_for(seat: Seat, message: ChatMessage) -> ChatMessage {
    let anyone = Viewer::new(Powers::NONE);
    super::message_for(anyone, seat_policy(seat), message)
}

/// May a participant do this in a conversation? Their roles never count
/// (F316, F326): each edits their own messages only, any participant pins and
/// sends files, nobody clears a reaction for everyone nor mentions everyone.
/// Nothing but the chat happens there (F315).
pub(crate) fn decide(action: Action) -> Decision {
    match action {
        Action::Pin
        | Action::In(
            ChannelAction::View
            | ChannelAction::Write
            | ChannelAction::React
            | ChannelAction::SendFiles,
            _,
        ) => Decision::Allowed(Why::Participant),
        Action::EditMessage(Ownership::Own) => Decision::Allowed(Why::Own),
        Action::EditMessage(Ownership::Others) => Decision::Denied(WhyNot::NotOwn),
        Action::GuestChat => Decision::Denied(WhyNot::Guest),
        Action::ClearReaction
        | Action::In(
            ChannelAction::MentionEveryone
            | ChannelAction::Speak
            | ChannelAction::Share
            | ChannelAction::Webcam
            | ChannelAction::Launch
            | ChannelAction::Control,
            _,
        )
        | Action::ManageChannels
        | Action::SetChannels
        | Action::ListMembers
        | Action::ManageBans
        | Action::ManageRoles
        | Action::ManageServer
        | Action::ManageConfig
        | Action::ModerateVoice
        | Action::ControlPlayback
        | Action::SpeakWithPriority
        | Action::ManageStorage
        | Action::ManageGifs
        | Action::ManagePreviews => Decision::Denied(WhyNot::Nobody),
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
/// `policy`, as they reach it (F112, F116)? In a channel, from their roles and
/// their floor; in a conversation whose participants are `seats`, only as one
/// of them, from their floor there.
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
    /// Not its manager (F318), or someone who does not see the members (F603).
    Forbidden,
    /// Leaving a direct message (F319), or removing oneself.
    InvalidState,
}

/// May participant `caller` do `action` in a conversation of `kind`
/// managed by `manager`? Only the manager adds, removes and renames, and
/// never removes themselves (they leave), as long as they see the members
/// (F603); everyone leaves a group, nobody
/// leaves a direct message (it is hidden instead, F325). The role gives
/// nothing (F326).
pub(crate) fn authorize_group(
    (caller, powers): (UserId, Powers),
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
            if manager != Some(caller) || may_converse(powers).is_err() =>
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
mod tests;
