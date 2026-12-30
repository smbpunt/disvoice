//! The entries of the registry, and the sightings they give (F586): every
//! entry comes, leaves and changes through here, so that none is missed.

use std::collections::{HashMap, hash_map};

use disvoice_protocol::{ServerMessage, Status, UserId};

use super::visibility::{self, Presence, Watcher};
use super::{Entry, OnlineSession};
use crate::hub::sightings::{OfflineMembers, Passage, Sighting};

/// Online sessions, one per identity.
#[derive(Debug, Default)]
pub(super) struct Entries {
    online: HashMap<UserId, Entry>,
    /// Seen since the last [`take_sightings`](Self::take_sightings).
    sightings: Vec<Sighting>,
    /// What became of the offline members since then.
    offline: OfflineMembers,
}

impl Entries {
    pub(super) fn get(&self, user_id: UserId) -> Option<&Entry> {
        self.online.get(&user_id)
    }

    /// To change anything but the status and the voice seat, which go
    /// through [`change`](Self::change).
    pub(super) fn get_mut(&mut self, user_id: UserId) -> Option<&mut Entry> {
        self.online.get_mut(&user_id)
    }

    pub(super) fn iter(&self) -> hash_map::Iter<'_, UserId, Entry> {
        self.online.iter()
    }

    pub(super) fn len(&self) -> usize {
        self.online.len()
    }

    /// Puts this session in, in place of that of the same user, returned.
    pub(super) fn insert(&mut self, entry: Entry) -> Option<Entry> {
        let user_id = entry.session.user.user_id;
        let now = entry.session.user.status;
        let old = self.online.get(&user_id);
        let before = old.map_or(Presence::Hidden, |old| old.seen_by(Watcher::Other));
        let old = old.map(|old| old.session.user.status);
        self.compare(before, entry.seen_by(Watcher::Other));
        if visibility::noted(now) {
            self.saw(&entry, Passage::Arrival);
        } else if old.is_some_and(visibility::noted) {
            self.saw(&entry, Passage::Departure);
        }
        self.online.insert(user_id, entry)
    }

    /// Takes the session of this user out.
    pub(super) fn remove(&mut self, user_id: UserId) -> Option<Entry> {
        let entry = self.online.remove(&user_id)?;
        self.compare(entry.seen_by(Watcher::Other), Presence::Hidden);
        if visibility::noted(entry.session.user.status) {
            self.saw(&entry, Passage::Departure);
        }
        Some(entry)
    }

    /// Takes every session out.
    pub(super) fn clear(&mut self) {
        let everyone: Vec<UserId> = self.online.keys().copied().collect();
        for user_id in everyone {
            self.remove(user_id);
        }
    }

    /// Applies `update` to the session of this user, if online; also returns
    /// what the others saw of it before.
    pub(super) fn change(
        &mut self,
        user_id: UserId,
        update: impl FnOnce(&mut Entry),
    ) -> Option<(Presence, &Entry)> {
        let entry = self.online.get_mut(&user_id)?;
        let before = entry.seen_by(Watcher::Other);
        let was = entry.session.user.status;
        update(entry);
        if let Some(passage) = passage(was, entry.session.user.status) {
            self.sightings.push(sighting(entry, passage));
        }
        self.offline = self
            .offline
            .and(offline(before, entry.seen_by(Watcher::Other)));
        Some((before, entry))
    }

    /// Who was seen since the last call, in order, and what became of the
    /// offline members.
    pub(super) fn take_sightings(&mut self) -> (Vec<Sighting>, OfflineMembers) {
        let seen = std::mem::take(&mut self.sightings);
        (seen, std::mem::take(&mut self.offline))
    }

    /// The others saw `before` of a member, and now see `after`.
    fn compare(&mut self, before: Presence, after: Presence) {
        self.offline = self.offline.and(offline(before, after));
    }

    fn saw(&mut self, entry: &Entry, passage: Passage) {
        self.sightings.push(sighting(entry, passage));
    }
}

fn sighting(entry: &Entry, passage: Passage) -> Sighting {
    let user = &entry.session.user;
    Sighting {
        user_id: user.user_id,
        nickname: user.nickname.clone(),
        passage,
    }
}

/// Is a member offline for the others, once what they see of them goes from
/// `before` to `after`? Exactly when `user_disconnected` tells it.
fn offline(before: Presence, after: Presence) -> OfflineMembers {
    match (before, after) {
        (Presence::Shown(_), Presence::Hidden) => OfflineMembers::Joined,
        (Presence::Hidden, Presence::Hidden | Presence::Shown(_))
        | (Presence::Shown(_), Presence::Shown(_)) => OfflineMembers::Same,
    }
}

/// What a change of status of a session amounts to.
fn passage(was: Status, now: Status) -> Option<Passage> {
    match (visibility::noted(was), visibility::noted(now)) {
        (false, true) => Some(Passage::Arrival),
        (true, false) => Some(Passage::Departure),
        (true, true) | (false, false) => None,
    }
}

/// Sends each session the message that `message_for` destines to it. A
/// session whose queue is full or closed is removed, and its departure
/// broadcast to all the others.
pub(super) fn deliver<F>(entries: &mut Entries, message_for: F)
where
    F: Fn(UserId, &OnlineSession) -> Option<ServerMessage>,
{
    let mut failed: Vec<UserId> = entries
        .iter()
        .filter(|(id, entry)| {
            message_for(**id, &entry.session)
                .is_some_and(|message| entry.outbox.try_send(message).is_err())
        })
        .map(|(id, _)| *id)
        .collect();
    while let Some(user_id) = failed.pop() {
        let Some(entry) = entries.remove(user_id) else {
            continue;
        };
        let seen = entry.seen_by(Watcher::Other);
        let user = &entry.session.user;
        let Some(gone) = visibility::announcement(user, seen, Presence::Hidden) else {
            continue;
        };
        failed.extend(
            entries
                .iter()
                .filter(|(_, entry)| entry.outbox.try_send(gone.clone()).is_err())
                .map(|(id, _)| *id),
        );
    }
}

#[cfg(test)]
mod tests;
