//! "Nobody hears you" (F442 to F446): when the audio chain must watch for a
//! voice lost behind a closed microphone, and what the interface does of its
//! alert. All of it stays on this machine: no command to a server may come
//! out of here (F447).

use disvoice_protocol::ChannelId;

use super::super::command::Command;
use super::AppModel;
use crate::audio::{Company, Toggle, UnheardSettings};
use crate::servers::ServerId;

impl AppModel {
    /// What the audio chain must watch for in this voice channel; outside
    /// voice (microphone level of the settings), nobody could hear me.
    pub(super) fn unheard_settings(&self, voice: Option<(ServerId, ChannelId)>) -> UnheardSettings {
        UnheardSettings {
            alert: Toggle::On,
            push_to_talk: Toggle::On,
            company: match voice {
                Some(_) => Company::Accompanied,
                None => Company::Alone,
            },
        }
    }

    /// The audio chain says that I speak and that nobody hears me.
    pub(crate) fn unheard(&mut self) -> Vec<Command> {
        #[cfg(test)]
        self.unheard_alerts
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Vec::new()
    }
}
