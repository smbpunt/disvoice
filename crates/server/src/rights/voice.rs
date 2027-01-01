//! Rights of the voice: who sees the voice of a channel, the invitation of
//! a member moved into a channel that they do not see (F110), who moderates the
//! voice of another (F108, F111), who speaks there (F605), and with priority
//! (F429).

use disvoice_protocol::{
    ChannelAction, ChannelId, ErrorCode, SpeechRight, UserId, VoiceLeaveReason,
};

use super::{
    Action, ChannelPolicy, Gesture, Occupant, Powers, RightsTable, Seated, Viewer, can_see_channel,
};

/// Does `viewer` see this channel in the layout, with its voice presences
/// and shares? An invited member sees the channel where they were moved (F110).
pub(crate) fn can_see_voice(viewer: Viewer, channel: ChannelId, policy: &ChannelPolicy) -> bool {
    can_see_channel(viewer.powers, policy) || viewer.guest == Some(channel)
}

/// Invitation of someone moved into this channel (F110): whoever does not see
/// it is invited there, the others do not need it.
pub(super) fn guest_seat(
    powers: Powers,
    channel: ChannelId,
    policy: &ChannelPolicy,
) -> Option<ChannelId> {
    (!can_see_channel(powers, policy)).then_some(channel)
}

impl RightsTable {
    /// May `user` join this channel? It exists, they see it and it is voice:
    /// `not_found` or `invalid_state` otherwise.
    pub(crate) fn may_join(&self, user: UserId, id: ChannelId) -> Result<(), ErrorCode> {
        let channel = self.channel(id).ok_or(ErrorCode::NotFound)?;
        // A hidden channel does not exist (`not_found`) before being text.
        self.authorize(user, channel.policy.action(ChannelAction::View))?;
        self.voice_channel(id).map(|_| ())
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
                ..Viewer::new(powers)
            };
            can_see_voice(viewer, id, &channel.policy)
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
        let met = self.met_in_voice(by, target.1);
        self.roles().act_on(by.0, (target.0, met), Gesture::Move)?;
        if !self.sees_channel(by.0, id) {
            return Err(ErrorCode::NotFound);
        }
        let policy = &self.voice_channel(id)?.policy;
        self.act_in_voice(by, target, Gesture::Move)?;
        // Nobody unknown is ever seated.
        let powers = self.powers_of(target.0).ok_or(ErrorCode::InvalidState)?;
        Ok(guest_seat(powers, id, policy).is_some())
    }

    /// May this occupant speak in this voice channel (F605)?
    pub(crate) fn may_speak(&self, occupant: Occupant, id: ChannelId) -> Result<(), ErrorCode> {
        self.authorize_inside(occupant, id, ChannelAction::Speak)
    }

    /// What everyone is told of it: do they speak there, or only listen?
    pub(crate) fn speech_right(&self, occupant: Occupant, id: ChannelId) -> SpeechRight {
        match self.may_speak(occupant, id) {
            Ok(()) => SpeechRight::Allowed,
            Err(_) => SpeechRight::ListenOnly,
        }
    }

    /// May this occupant speak with priority in this voice channel (F429)?
    /// Whoever moderates the voice, if they may speak there.
    pub(crate) fn may_speak_with_priority(
        &self,
        occupant: Occupant,
        id: ChannelId,
    ) -> Result<(), ErrorCode> {
        self.authorize(occupant.0, Action::SpeakWithPriority)?;
        self.may_speak(occupant, id)
    }
}
