//! What the server lets someone do in a channel, for the tests.

use disvoice_protocol::{ChannelAction, ChannelActions, ChannelType};

use crate::state::Role;

/// What someone of this role may do in a channel of this type, every setting
/// being the one of a new server whose channels are open to everyone.
pub(crate) fn starting(role: Role, channel: ChannelType) -> ChannelActions {
    let kept = |action: &ChannelAction| match action {
        ChannelAction::MentionEveryone | ChannelAction::Control => role == Role::Admin,
        ChannelAction::View
        | ChannelAction::Write
        | ChannelAction::React
        | ChannelAction::SendFiles
        | ChannelAction::Speak
        | ChannelAction::Share
        | ChannelAction::Webcam
        | ChannelAction::Launch => true,
    };
    let existing = ChannelAction::ALL.into_iter();
    let existing = existing.filter(|action| action.exists_in(channel));
    existing.filter(kept).collect()
}

/// These actions, without the ones that `removed` names.
pub(crate) fn without(can: ChannelActions, removed: &[ChannelAction]) -> ChannelActions {
    can.iter()
        .filter(|action| !removed.contains(action))
        .collect()
}
