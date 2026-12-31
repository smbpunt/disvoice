//! Rights of the voice: who sees the voice of a channel, the invitation of
//! a member moved into a reserved channel (F110), who moderates the voice
//! of another (F108, F111), who speaks with priority (F429).

use disvoice_protocol::{
    ChannelAudience, ChannelId, ChannelInfo, ChannelKind, ErrorCode, UserId, VoiceLeaveReason,
};

use super::{
    Action, ChannelPolicy, Denied, Gesture, HistoryFloor, Powers, RightsTable, Seated, Viewer,
    can_see_channel,
};
use crate::server_info::Layout;

/// Does `viewer` see this channel in the layout, with its voice presences
/// and shares? An invited member sees the reserved channel where they
/// were moved (F110).
pub(crate) fn can_see_voice(viewer: Viewer, channel: ChannelId, audience: ChannelAudience) -> bool {
    can_see_channel(viewer.powers, audience) || viewer.guest == Some(channel)
}

/// Invitation of someone moved into this channel (F110): whoever does not see
/// it is invited there, the others do not need it.
pub(super) fn guest_seat(
    powers: Powers,
    channel: ChannelId,
    audience: ChannelAudience,
) -> Option<ChannelId> {
    (!can_see_channel(powers, audience)).then_some(channel)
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
        let seen = self.powers_of(user).is_some_and(|powers| {
            let guest = guest.then_some(id);
            let viewer = Viewer {
                guest,
                ..Viewer::new(powers, HistoryFloor::default())
            };
            can_see_voice(viewer, id, channel.audience)
        });
        (!seen).then_some(VoiceLeaveReason::Restricted)
    }

    /// May `by` move `target` to this channel (F110, F600)? Whether they are a
    /// guest there; `not_found` or `invalid_state` for the channel, which one
    /// must see, being its guest does not count; `invalid_state` for someone out of the voice that one sees.
    pub(crate) fn may_move(
        &self,
        by: Seated,
        target: Seated,
        id: ChannelId,
    ) -> Result<bool, ErrorCode> {
        // The right and the rank first, then both channels.
        self.roles().act_on(by.0, target.0, Gesture::Move)?;
        if !self.sees_channel(by.0, id) {
            return Err(ErrorCode::NotFound);
        }
        let audience = voice_channel(self.layout(), id)?.audience;
        self.act_in_voice(by, target, Gesture::Move)?;
        // Nobody unknown is ever seated.
        let powers = self.powers_of(target.0).ok_or(ErrorCode::InvalidState)?;
        Ok(guest_seat(powers, id, audience).is_some())
    }

    /// May `user` speak with priority (F429)?
    pub(crate) fn may_speak_with_priority(&self, user: UserId) -> Result<(), Denied> {
        self.authorize(user, Action::SpeakWithPriority)
    }
}
