//! Actions of the "Direct messages" section of the displayed server, of
//! its groups and of the member picker (F318 to F321, F323, F325). A
//! click on a row is [`super::Intent::SelectChannel`], as for a channel:
//! a conversation is a place of chat.

use disvoice_protocol::{ChannelId, UserId};

use crate::servers::ServerId;

/// Action on the direct messages of the displayed server.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DirectIntent {
    /// "See more": the next 50 conversations (F323).
    More,
    /// "Hide": the conversation leaves my list, nothing erased (F325).
    Hide(ChannelId),
    /// "+": the member picker, for a direct message or a new group (F321).
    NewConversation,
    /// "Add": the member picker, for this group (F318, its manager).
    AddParticipants(ChannelId),
    /// Ticks or unticks a member of the picker.
    Pick(UserId),
    /// Validates the picker: one member opens our direct message, several
    /// create a group, or are added to the group.
    ConfirmPick,
    /// Action on a participant of a group (F380).
    Participant(ParticipantIntent),
    /// "Rename": the window of the name of this group (its manager).
    Rename(ChannelId),
    /// Validates the name typed; empty, the group has none.
    ConfirmRename,
    /// "Leave the group": the question first (F319).
    Leave(ChannelId),
    /// "Leave" of the question.
    ConfirmLeave,
    /// « Bloquer » this member of this server, from their card (F335).
    Block(ServerId, UserId),
    /// « Débloquer » this member of this server: from their card, the
    /// composer of our direct message or the "Profile" tab (F335, F336).
    Unblock(ServerId, UserId),
}

/// Action on a participant of a group, for its manager (F380).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ParticipantIntent {
    /// Right click on a participant: the menu that removes them.
    OpenMenu(ChannelId, UserId),
    /// A press outside the menu: it closes.
    CloseMenu,
    /// « Retirer du groupe »: the question first.
    Remove(ChannelId, UserId),
    /// « Retirer » of the question: removes the participant (F318).
    ConfirmRemove,
}
