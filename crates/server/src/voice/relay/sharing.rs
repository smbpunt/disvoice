//! Announced screen shares (F118, F120, F124): signaling and state.
//! The rules live in `voice::shares`; here, their effects on
//! presence and broadcasts. The screen task, which relays the media,
//! learns each change (`VoiceEvent`).

use disvoice_protocol::{
    ChannelId, ErrorCode, ServerMessage, ShareAudio, ShareSource, ShareStopReason, UserId,
};

use super::{Notice, Relay};
use crate::voice::VoiceSnapshot;
use crate::voice::presence::Participant;
use crate::voice::screen::VoiceEvent;

impl Relay {
    /// Voice channel of the session of `who`, if they are in one.
    pub(crate) fn seat_channel(
        &self,
        Participant { user, serial }: Participant,
    ) -> Option<ChannelId> {
        self.presence.channel_of_session(user, serial)
    }

    /// Announces the share of `who` in `channel`, where their sharing right
    /// was verified; `invalid_state` if they are no longer there.
    pub(crate) fn start_share(
        &mut self,
        who: Participant,
        channel: ChannelId,
        source: ShareSource,
        audio: ShareAudio,
    ) -> Result<(), ErrorCode> {
        if self.seat_channel(who) != Some(channel) {
            return Err(ErrorCode::InvalidState);
        }
        let share = self.shares.start(who.user, channel, source, audio)?;
        self.tell_screen(VoiceEvent::ShareStarted(who.user, audio));
        let started = ServerMessage::ShareStarted { share };
        self.notices.push(Notice::Channel(channel, started));
        Ok(())
    }

    /// Stops the share of `sharer`; `not_found` if they do not share.
    pub(crate) fn stop_share(
        &mut self,
        sharer: UserId,
        reason: ShareStopReason,
    ) -> Result<(), ErrorCode> {
        let share = self.shares.stop(sharer).ok_or(ErrorCode::NotFound)?;
        self.tell_screen(VoiceEvent::ShareStopped(sharer));
        self.announce_stop(share.user_id, share.channel_id, reason);
        Ok(())
    }

    /// Stops the shares of these users, if they still share.
    pub(crate) fn stop_shares(&mut self, sharers: &[UserId], reason: ShareStopReason) {
        for sharer in sharers {
            // A share already stopped in the meantime has nothing to announce.
            let _ = self.stop_share(*sharer, reason);
        }
    }

    /// `who` watches the share of `sharer` (F120), or nothing if it is not in
    /// their channel; `invalid_state` outside voice.
    pub(crate) fn watch(&mut self, who: Participant, sharer: UserId) -> Result<(), ErrorCode> {
        let seat = self.seat_channel(who);
        let viewer = who.user;
        let event = match self.shares.watch(viewer, seat, sharer)? {
            Some(sharer) => VoiceEvent::Watch { viewer, sharer },
            None => VoiceEvent::Unwatch(viewer),
        };
        self.tell_screen(event);
        Ok(())
    }

    /// `who` watches nothing anymore.
    pub(crate) fn unwatch(&mut self, who: Participant) {
        self.shares.unwatch(who.user);
        self.tell_screen(VoiceEvent::Unwatch(who.user));
    }

    /// Presences and shares, for `welcome` and `view_refreshed`.
    pub(crate) fn snapshot(&self) -> VoiceSnapshot {
        VoiceSnapshot {
            states: self.presence.states(self.mutes.set()),
            shares: self.shares.all(),
        }
    }

    /// Broadcasts the stop of a share to those who see its channel.
    pub(super) fn announce_stop(
        &mut self,
        user: UserId,
        channel: ChannelId,
        reason: ShareStopReason,
    ) {
        let stopped = ServerMessage::ShareStopped {
            user_id: user,
            channel_id: channel,
            reason,
        };
        self.notices.push(Notice::Channel(channel, stopped));
    }
}
