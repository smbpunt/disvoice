//! Who receives the queue of a voice channel (F543).

use super::super::playback::QueueBroadcast;
use super::super::scope::Scope;
use super::{Roster, deliver};
use crate::rights::playback::sees_queue;

impl Roster {
    /// Sends a message on the queue of a voice channel to those who are in it
    /// and to the admins, as long as they see the channel.
    pub(crate) fn broadcast_queue(&mut self, broadcast: &QueueBroadcast) {
        let QueueBroadcast {
            channel,
            present,
            message,
        } = broadcast;
        let scope = Scope::Channel(*channel);
        let policies = &self.policies;
        deliver(&mut self.entries, |user, session| {
            let seated = present.contains(&user);
            (sees_queue(session.user.role, seated)
                && policies.admits(user, session.viewer(), scope))
            .then(|| message.clone())
        });
    }
}

#[cfg(test)]
mod tests {
    use disvoice_protocol::{ChannelId, PlaybackEvent, Role, ServerMessage};
    use tokio::sync::mpsc;

    use super::super::tests::{drain, limit, roster, session, user};
    use super::*;

    /// F543: those inside and the admins; not the other members, nor someone
    /// inside from whom the channel was just hidden.
    #[test]
    fn a_queue_reaches_those_inside_and_the_admins() {
        for (channel, reached) in [(1, [true, false, true]), (2, [false, false, true])] {
            let mut roster = roster();
            let mut inboxes = Vec::new();
            for (id, role) in [(1, Role::Member), (2, Role::Member), (3, Role::Admin)] {
                let (outbox, inbox) = mpsc::channel(8);
                roster.join(session(id, role, 0), outbox, limit(5)).unwrap();
                inboxes.push(inbox);
            }
            let channel = ChannelId::new(channel).unwrap();
            let message = ServerMessage::Playback(PlaybackEvent::PlaybackQueueChanged {
                channel_id: channel,
                volume: Default::default(),
                entries: Default::default(),
            });
            roster.broadcast_queue(&QueueBroadcast {
                channel,
                present: vec![user(1).user_id],
                message: message.clone(),
            });
            let told: Vec<bool> = inboxes
                .iter_mut()
                .map(|inbox| drain(inbox).contains(&message))
                .collect();
            assert_eq!(told, reached, "{channel:?}");
        }
    }
}
