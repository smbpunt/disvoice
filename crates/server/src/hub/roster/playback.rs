//! Who receives the queue of a voice channel (F543), and the late answer to
//! a launch.

use disvoice_protocol::ServerMessage;

use super::super::playback::QueueBroadcast;
use super::super::scope::Scope;
use super::{Roster, deliver};
use crate::rights::SessionKey;
use crate::rights::playback::sees_queue;

impl Roster {
    /// Sends the messages on a queue of a voice channel to those who are in it
    /// and to those who moderate the voice, as long as they see the channel.
    pub(crate) fn broadcast_queue(&mut self, broadcast: &QueueBroadcast) {
        let QueueBroadcast {
            channel,
            present,
            messages,
        } = broadcast;
        let scope = Scope::Channel(*channel);
        let policies = &self.policies;
        for message in messages {
            deliver(&mut self.entries, &self.policies, |user, session| {
                let seated = present.contains(&user);
                (sees_queue(session.powers, seated)
                    && policies.admits(user, session.viewer(), scope))
                .then(|| message.clone())
            });
        }
    }

    /// Sends `message` to this very session; to nobody if it is over, a newer
    /// one of the same user included.
    pub(crate) fn answer(&mut self, session: SessionKey, message: ServerMessage) {
        let current = self.entries.get(session.user);
        if current.is_some_and(|entry| entry.serial == session.serial) {
            self.send_to(session.user, message);
        }
    }
}

#[cfg(test)]
mod tests {
    use disvoice_protocol::{
        ChannelId, PlaybackEvent, PlaybackFailure, PlaybackMedia, PlaybackQueueChange, RequestId,
        ServerMessage,
    };
    use tokio::sync::mpsc;

    use super::super::tests::{drain, limit, roster, session, user};
    use super::*;
    use crate::rights::fixtures::Rank;

    /// F543: those inside and the admins; not the other members, nor someone
    /// inside from whom the channel was just hidden.
    #[test]
    fn a_queue_reaches_those_inside_and_the_admins() {
        for (channel, reached) in [(1, [true, false, true]), (2, [false, false, true])] {
            let mut roster = roster();
            let mut inboxes = Vec::new();
            for (id, role) in [(1, Rank::Member), (2, Rank::Member), (3, Rank::Admin)] {
                let (outbox, inbox) = mpsc::channel(8);
                roster.join(session(id, role), outbox, limit(5)).unwrap();
                inboxes.push(inbox);
            }
            let channel = ChannelId::new(channel).unwrap();
            let message = ServerMessage::Playback(PlaybackEvent::PlaybackQueueChanged {
                channel_id: channel,
                media: PlaybackMedia::Music,
                change: PlaybackQueueChange::Replaced {
                    entries: Default::default(),
                },
            });
            roster.broadcast_queue(&QueueBroadcast {
                channel,
                present: vec![user(1).user_id],
                messages: vec![message.clone()],
            });
            let told: Vec<bool> = inboxes
                .iter_mut()
                .map(|inbox| drain(inbox).contains(&message))
                .collect();
            assert_eq!(told, reached, "{channel:?}");
        }
    }

    /// A late answer never reaches the next session of the same person, which
    /// numbers its requests anew.
    #[test]
    fn an_answer_reaches_the_session_that_asked_only() {
        let mut roster = roster();
        let mut join = || {
            let (outbox, inbox) = mpsc::channel(8);
            let joined = roster.join(session(1, Rank::Member), outbox, limit(5));
            (joined.unwrap().serial, inbox)
        };
        let ((first, _), (second, mut inbox)) = (join(), join());
        let message = ServerMessage::Playback(PlaybackEvent::PlaybackFailed {
            request_id: RequestId(1),
            reason: PlaybackFailure::RateLimited,
        });
        for (serial, reached) in [(first, false), (second, true)] {
            let session = SessionKey {
                user: user(1).user_id,
                serial,
            };
            roster.answer(session, message.clone());
            assert_eq!(drain(&mut inbox).contains(&message), reached);
        }
    }
}
