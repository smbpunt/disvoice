//! Rights of the voice: who sees the voice of a channel, the invitation of
//! a member moved into a reserved channel (F110), who moderates the voice
//! of another (F108, F111), who speaks with priority (F429).

use disvoice_protocol::{ChannelAudience, ChannelId, Role, UserId};

use super::{Action, Denied, Ownership, Viewer, authorize, can_see_channel};

/// Does `viewer` see this channel in the layout, with its voice presences
/// and shares? An invited member sees the reserved channel where they
/// were moved (F110).
pub(crate) fn can_see_voice(viewer: Viewer, channel: ChannelId, audience: ChannelAudience) -> bool {
    can_see_channel(viewer.role, audience) || viewer.guest == Some(channel)
}

/// Invitation of a user of this role moved into this channel (F110):
/// a member in a reserved channel is invited there, an admin does not
/// need one.
pub(crate) fn guest_seat(
    role: Role,
    channel: ChannelId,
    audience: ChannelAudience,
) -> Option<ChannelId> {
    (!can_see_channel(role, audience)).then_some(channel)
}

/// Authorizes `caller`, of role `role`, to moderate the voice of `target`
/// (F108, F110, F111).
pub(crate) fn authorize_voice_moderation(
    role: Role,
    caller: UserId,
    target: UserId,
) -> Result<(), Denied> {
    authorize(role, Action::ModerateVoice(Ownership::of(caller, target)))
}

/// Authorizes a user of this role to speak with priority in the voice
/// channel where they are (F429).
pub(crate) fn authorize_priority(role: Role) -> Result<(), Denied> {
    authorize(role, Action::SpeakWithPriority)
}
