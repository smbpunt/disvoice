//! Rights of the voice: who sees the voice of a channel, the invitation of
//! a member moved into a reserved channel (F110), who moderates the voice
//! of another (F108, F111), who speaks with priority (F429).

use disvoice_protocol::{
    ChannelAudience, ChannelId, ChannelInfo, ChannelKind, ErrorCode, Role, UserId, VoiceLeaveReason,
};

use super::{
    Action, ChannelPolicy, Denied, HistoryFloor, Ownership, RightsTable, Viewer, authorize,
    can_see_channel,
};
use crate::server_info::Layout;

/// Does `viewer` see this channel in the layout, with its voice presences
/// and shares? An invited member sees the reserved channel where they
/// were moved (F110).
pub(crate) fn can_see_voice(viewer: Viewer, channel: ChannelId, audience: ChannelAudience) -> bool {
    can_see_channel(viewer.role, audience) || viewer.guest == Some(channel)
}

/// Invitation of a user of this role moved into this channel (F110):
/// a member in a reserved channel is invited there, an admin does not
/// need one.
pub(super) fn guest_seat(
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

/// Voice channel of the layout: `not_found` if it does not exist,
/// `invalid_state` if it is text.
pub(crate) fn voice_channel(layout: &Layout, id: ChannelId) -> Result<&ChannelInfo, ErrorCode> {
    let channel = layout.channels.iter().find(|channel| channel.id == id);
    let channel = channel.ok_or(ErrorCode::NotFound)?;
    match channel.kind {
        ChannelKind::Voice { .. } => Ok(channel),
        ChannelKind::Text => Err(ErrorCode::InvalidState),
    }
}

impl RightsTable {
    /// May `user` join this channel? It exists, they see it and it is voice:
    /// `not_found` or `invalid_state` otherwise.
    pub(crate) fn may_join(&self, user: UserId, id: ChannelId) -> Result<(), ErrorCode> {
        let channel = self.channel(id).ok_or(ErrorCode::NotFound)?;
        // A hidden channel does not exist (`not_found`) before being text.
        self.authorize(user, Action::UseVoice(ChannelPolicy::of(channel)))?;
        voice_channel(self.layout(), id).map(|_| ())
    }

    /// Why `user`, seated in this channel as a guest or not (F110), may not
    /// stay there: it is gone (`deleted`) or hidden from them (`restricted`,
    /// F136). `None`: they stay.
    pub(crate) fn lost_seat(
        &self,
        user: UserId,
        id: ChannelId,
        guest: bool,
    ) -> Option<VoiceLeaveReason> {
        let Some(channel) = self.channel(id) else {
            return Some(VoiceLeaveReason::Deleted);
        };
        let seen = self.role_of(user).is_some_and(|role| {
            let guest = guest.then_some(id);
            let viewer = Viewer {
                guest,
                ..Viewer::new(role, HistoryFloor::default())
            };
            can_see_voice(viewer, id, channel.audience)
        });
        (!seen).then_some(VoiceLeaveReason::Restricted)
    }

    /// May `caller` move `target` to this channel (F110)? Whether they are a
    /// guest there; `not_found` or `invalid_state` for the channel.
    pub(crate) fn may_move(
        &self,
        caller: UserId,
        target: UserId,
        id: ChannelId,
    ) -> Result<bool, ErrorCode> {
        self.may_moderate_voice(caller, target)?;
        let audience = voice_channel(self.layout(), id)?.audience;
        // Nobody unknown is ever seated.
        let role = self.role_of(target).ok_or(ErrorCode::InvalidState)?;
        Ok(guest_seat(role, id, audience).is_some())
    }

    /// May `caller` moderate the voice of `target` (F108, F110, F111)?
    pub(crate) fn may_moderate_voice(&self, caller: UserId, target: UserId) -> Result<(), Denied> {
        self.authorize(caller, Action::ModerateVoice(Ownership::of(caller, target)))
    }

    /// May `user` speak with priority (F429)?
    pub(crate) fn may_speak_with_priority(&self, user: UserId) -> Result<(), Denied> {
        self.authorize(user, Action::SpeakWithPriority)
    }
}
