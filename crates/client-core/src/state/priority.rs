//! Priority speaker as the server tells it: who holds the priority in my
//! voice channel (F440) and the attenuation of the server (F437).

use disvoice_protocol::{PriorityAttenuation, PriorityEvent, UserId};

use super::ServerState;

impl ServerState {
    /// Applies a message of protocol 11.
    pub(super) fn priority_event(&mut self, event: &PriorityEvent) {
        match event {
            PriorityEvent::PrioritySpeakerChanged {
                user_id,
                channel_id,
                state,
            } => self.voice.priority_changed(*user_id, *channel_id, *state),
            PriorityEvent::PriorityAttenuationChanged { percent } => {
                self.priority_attenuation = *percent;
            }
        }
    }

    /// Does this user speak with priority in my voice channel? Always no
    /// for another channel: the server does not tell it (F440).
    pub fn is_priority_speaker(&self, user_id: UserId) -> bool {
        self.voice.has_priority(user_id)
    }

    /// All those who speak with priority in my voice channel, in no
    /// particular order.
    pub fn priority_speakers(&self) -> impl Iterator<Item = UserId> {
        self.voice.priority_speakers()
    }

    /// How much a priority speaker lowers the others on this server (F437).
    pub fn priority_attenuation(&self) -> PriorityAttenuation {
        self.priority_attenuation
    }
}
