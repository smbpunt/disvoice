//! Priority speakers (F429, F440, F441): the only start and the only end of
//! a priority, announced to the sessions present in the voice channel.

use disvoice_protocol::{
    ChannelId, ErrorCode, PriorityEvent, PriorityState, SelfVoice, ServerMessage, UserId,
};

use super::{Notice, Relay};
use crate::voice::presence::Participant;

impl Relay {
    /// `set_priority_speaker`, right already verified: `invalid_state`
    /// outside voice or from another session. A request that changes nothing
    /// announces nothing.
    pub(crate) fn set_priority(
        &mut self,
        Participant { user, serial }: Participant,
        state: PriorityState,
    ) -> Result<(), ErrorCode> {
        let channel = self.seat(user, serial)?;
        match state {
            PriorityState::Priority => self.start_priority(user, channel),
            PriorityState::Normal => {
                self.end_priority(user);
                Ok(())
            }
        }
    }

    /// `user`, seated in `channel`, starts speaking with priority; muted by
    /// an admin, or declared muted or deafened: `invalid_state` (F441).
    fn start_priority(&mut self, user: UserId, channel: ChannelId) -> Result<(), ErrorCode> {
        let self_voice = self.presence.seat_of(user).map(|seat| seat.self_voice);
        if self_voice != Some(SelfVoice::Open) || self.mutes.contains(user) {
            return Err(ErrorCode::InvalidState);
        }
        if self.priority.start(user, channel) {
            self.announce_priority(user, channel, PriorityState::Priority);
        }
        Ok(())
    }

    /// `user` no longer speaks with priority, whatever the reason (F441):
    /// those present in the channel learn it. No effect if they did not.
    pub(crate) fn end_priority(&mut self, user: UserId) {
        if let Some(channel) = self.priority.end(user) {
            self.announce_priority(user, channel, PriorityState::Normal);
        }
    }

    /// Tells `arrived`, just seated in `channel`, who speaks there with
    /// priority (F440); after their `voice_joined`.
    pub(super) fn tell_priorities(&mut self, arrived: UserId, channel: ChannelId) {
        for speaker in self.priority.in_channel(channel) {
            let message = priority_changed(speaker, channel, PriorityState::Priority);
            self.notices
                .push(Notice::Present(channel, arrived, message));
        }
    }

    fn announce_priority(&mut self, user: UserId, channel: ChannelId, state: PriorityState) {
        for present in self.presence.members(channel) {
            let message = priority_changed(user, channel, state);
            self.notices
                .push(Notice::Present(channel, present, message));
        }
    }
}

fn priority_changed(user: UserId, channel: ChannelId, state: PriorityState) -> ServerMessage {
    ServerMessage::Priority(PriorityEvent::PrioritySpeakerChanged {
        user_id: user,
        channel_id: channel,
        state,
    })
}
