//! What each session is told of a user when something changes for the others
//! (F286, F602): where the user stood before, where they stand after, both seen
//! by the eyes of each session. Every message leaves through [`deliver`], the
//! departure of a session that no longer listens included.

use disvoice_protocol::{OnlineUser, ServerMessage, Status, UserId};

use super::super::scope::{Person, Policies};
use super::OnlineSession;
use super::entries::Entries;
use super::visibility::{self, Presence, Watcher};
use crate::rights::{Powers, Viewer};

/// What decides, at one instant, what the others see of a connected user.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Stand {
    /// Who, and where in voice.
    pub(super) person: Person,
    /// What they may do.
    pub(super) powers: Powers,
    /// The status they chose.
    pub(super) status: Status,
}

impl Stand {
    /// How this session sees them.
    pub(super) fn seen_by(
        self,
        policies: &Policies,
        reader: (UserId, Viewer),
    ) -> (Watcher, Presence) {
        let target = (self.person, self.powers);
        let known = policies.acquaintance_of(reader, target, None);
        let watcher = Watcher::of(reader.0, self.person.user, known);
        let in_voice = self.person.seat.is_some();
        let seen = visibility::presence(self.status, in_voice, watcher);
        (watcher, seen)
    }
}

/// What a session is told of `user`, who stood `before` and stands `after`;
/// `None` when they are not connected.
pub(super) fn told(
    policies: &Policies,
    reader: (UserId, Viewer),
    user: &OnlineUser,
    (before, after): (Option<Stand>, Option<Stand>),
) -> Option<ServerMessage> {
    let seen = |stand: Option<Stand>| stand.map(|stand| stand.seen_by(policies, reader));
    let (before, after) = (seen(before), seen(after));
    let (watcher, _) = after.or(before)?;
    let presence = |seen: Option<(Watcher, Presence)>| seen.map_or(Presence::Hidden, |seen| seen.1);
    visibility::announcement(user, watcher, (presence(before), presence(after)))
}

/// Sends each session the message that `message_for` destines to it. A session
/// whose queue is full or closed is removed, and its departure told to those
/// who saw it, as if it had left.
pub(super) fn deliver<F>(entries: &mut Entries, policies: &Policies, message_for: F)
where
    F: Fn(UserId, &OnlineSession) -> Option<ServerMessage>,
{
    let mut failed = send(entries, message_for);
    while let Some(user_id) = failed.pop() {
        let Some(gone) = entries.remove(user_id) else {
            continue;
        };
        let (user, stand) = (&gone.session.user, gone.stand());
        failed.extend(send(entries, |reader, session| {
            let reader = (reader, session.viewer());
            told(policies, reader, user, (Some(stand), None))
        }));
    }
}

/// Sends each session its message; those that do not take it.
fn send<F>(entries: &Entries, message_for: F) -> Vec<UserId>
where
    F: Fn(UserId, &OnlineSession) -> Option<ServerMessage>,
{
    let refused = entries.iter().filter(|(id, entry)| {
        message_for(**id, &entry.session)
            .is_some_and(|message| entry.outbox.try_send(message).is_err())
    });
    refused.map(|(id, _)| *id).collect()
}

impl super::Entry {
    /// Where and how the others may see this user.
    pub(super) fn stand(&self) -> Stand {
        Stand {
            person: Person {
                user: self.session.user.user_id,
                seat: self.seat,
            },
            powers: self.session.powers,
            status: self.session.user.status,
        }
    }
}
