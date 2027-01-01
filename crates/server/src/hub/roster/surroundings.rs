//! Whom someone who does not see the members sees around them (F602): the
//! staff, and the people of the voice channels that they see. When their
//! channels or the staff change, those who appear or disappear are told to them
//! one by one. Whoever sees the members sees everyone all along; whoever begins
//! or stops seeing them receives a whole new state (`view::refresh`).

use std::collections::{BTreeSet, HashMap};

use disvoice_protocol::{ServerMessage, UserId};

use super::Roster;
use super::stand::Stand;
use super::visibility::{self, Presence};
use crate::rights::{Company, sees_everybody};

/// Where someone stands, and how they are seen.
type Sighting = (Stand, Presence);

/// The others that someone sees at one instant; `None` for whoever sees
/// everybody.
#[derive(Debug)]
pub(super) struct Surroundings(Option<HashMap<UserId, Sighting>>);

impl Roster {
    /// The others that `reader` sees now.
    pub(super) fn surroundings(&self, reader: UserId) -> Surroundings {
        let viewer = self.viewer_of(reader);
        if sees_everybody(viewer.powers) {
            return Surroundings(None);
        }
        let others = self.entries.iter().filter(|(user, _)| **user != reader);
        let seen = others.filter_map(|(user, entry)| {
            let stand = entry.stand();
            let (_, seen) = stand.seen_by(&self.policies, (reader, viewer));
            (seen != Presence::Hidden).then_some((*user, (stand, seen)))
        });
        Surroundings(Some(seen.collect()))
    }

    /// Tells `reader` who appeared and who disappeared since `before`.
    pub(super) fn tell_surroundings(&mut self, reader: UserId, before: &Surroundings) {
        let now = self.surroundings(reader);
        let (Some(before), Some(now)) = (&before.0, &now.0) else {
            return;
        };
        let met: BTreeSet<UserId> = before.keys().chain(now.keys()).copied().collect();
        let changes: Vec<ServerMessage> = met
            .into_iter()
            .filter_map(|user| {
                self.change_around(reader, user, (before.get(&user), now.get(&user)))
            })
            .collect();
        for change in changes {
            self.send_to(reader, change);
        }
    }

    fn change_around(
        &self,
        reader: UserId,
        user: UserId,
        (before, now): (Option<&Sighting>, Option<&Sighting>),
    ) -> Option<ServerMessage> {
        let eyes = (reader, self.viewer_of(reader));
        let Some(entry) = self.entries.get(user) else {
            // Their session ended meanwhile: told then, unless `reader` had
            // already stopped seeing them.
            let (stand, _) = *before?;
            let stand = Stand {
                powers: self.policies.powers_of(user),
                ..stand
            };
            let (_, still) = stand.seen_by(&self.policies, eyes);
            let untold = still == Presence::Hidden;
            return untold.then_some(ServerMessage::UserDisconnected { user_id: user });
        };
        let (watcher, _) = entry.stand().seen_by(&self.policies, eyes);
        let seen = |side: Option<&Sighting>| side.map_or(Presence::Hidden, |side| side.1);
        visibility::announcement(&entry.session.user, watcher, (seen(before), seen(now)))
    }

    /// Sends a full state gathered elsewhere to this user. Whom they see is that
    /// of this instant: someone gone since it was gathered would stay there for
    /// ever, whoever sees them no longer hearing of them.
    pub(crate) fn send_state(&mut self, user: UserId, mut message: ServerMessage) {
        if let ServerMessage::ViewRefreshed { server } = &mut message {
            server.users = self.users_for(user);
        }
        self.send_to(user, message);
    }

    /// Whom `reader` sees in voice; nobody for whoever sees everybody, to whom
    /// it changes nothing.
    pub(crate) fn company_of(&self, reader: UserId) -> Company {
        let viewer = self.viewer_of(reader);
        if sees_everybody(viewer.powers) {
            return Company::default();
        }
        let entries = self.entries.iter();
        let seated = entries.filter(|(_, entry)| {
            let channel = entry.seat;
            channel.is_some_and(|channel| self.policies.sees_voice(viewer, channel))
        });
        Company::of(seated.map(|(user, _)| *user))
    }
}

#[cfg(test)]
mod tests;
