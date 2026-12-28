//! Who speaks (F25, F171): only those seated in the voice channel are told,
//! the speaker included. The relay remembers it, for whoever arrives in the
//! middle of a sentence, or is handed their whole view again.

use disvoice_protocol::{ChannelId, ErrorCode, ServerMessage, SpeakingState, UserId};

use super::Relay;
use crate::voice::presence::Participant;

impl Relay {
    /// `set_speaking`: start or end of speech (F25). A user muted by an admin
    /// does not speak (F108). A request that changes nothing announces
    /// nothing.
    pub(crate) fn set_speaking(
        &mut self,
        Participant { user, serial }: Participant,
        state: SpeakingState,
    ) -> Result<(), ErrorCode> {
        let channel = self.seat(user, serial)?;
        if self.mutes.contains(user) {
            return Err(ErrorCode::InvalidState);
        }
        match state {
            SpeakingState::Speaking => {
                if self.speaking.start(user, channel) {
                    self.tell_channel(channel, speaking_changed(user, channel, state));
                }
            }
            SpeakingState::Silent => self.end_speaking(user),
        }
        Ok(())
    }

    /// `user`, still in their channel, no longer speaks: those present learn
    /// it. No effect if they did not. A departure ends it without a word:
    /// `voice_left` says enough.
    pub(super) fn end_speaking(&mut self, user: UserId) {
        if let Some(channel) = self.speaking.end(user) {
            let silent = speaking_changed(user, channel, SpeakingState::Silent);
            self.tell_channel(channel, silent);
        }
    }

    /// Tells `seated`, who is in `channel`, who speaks there: on their
    /// arrival, after their `voice_joined`, and after `view_refreshed`.
    pub(super) fn tell_speakers(&mut self, seated: UserId, channel: ChannelId) {
        for speaker in self.speaking.in_channel(channel) {
            let message = speaking_changed(speaker, channel, SpeakingState::Speaking);
            self.tell_seated(seated, channel, message);
        }
    }

    /// Tells `reader`, whose session was just handed its whole state, what
    /// this state does not say: who watches the shares (F460), who speaks in
    /// their channel.
    pub(crate) fn catch_up(&mut self, reader: UserId) {
        self.tell_all_watchers(reader);
        if let Some(channel) = self.presence.channel_of(reader) {
            self.tell_speakers(reader, channel);
        }
    }
}

fn speaking_changed(user: UserId, channel: ChannelId, state: SpeakingState) -> ServerMessage {
    ServerMessage::SpeakingChanged {
        user_id: user,
        channel_id: channel,
        state,
    }
}
