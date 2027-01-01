//! Since when everyone reads each channel (F54, F608): a floor as long as they
//! see it, whatever its history, connected or not. It gives no right, only a
//! date: seeing the channel is still decided by the roles. Without a floor,
//! nothing of the channel is readable.

use std::collections::{HashMap, HashSet};

use disvoice_protocol::{ChannelId, UserId};

use super::{HistoryFloor, Powers, Sight, can_see_channel};

/// Floor of each person in each channel that they see.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Accesses(HashMap<(ChannelId, UserId), HistoryFloor>);

/// What differs between the floors and who sees what.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct AccessChange {
    /// Who now sees a channel, in the order of the channels then of the people.
    pub(crate) gained: Vec<(ChannelId, UserId)>,
    /// Who no longer sees one, or whose channel is gone.
    pub(crate) lost: Vec<(ChannelId, UserId)>,
}

impl AccessChange {
    /// Does nothing differ?
    pub(crate) fn is_empty(&self) -> bool {
        self.gained.is_empty() && self.lost.is_empty()
    }
}

impl Accesses {
    /// These floors.
    pub(crate) fn of(
        floors: impl IntoIterator<Item = ((ChannelId, UserId), HistoryFloor)>,
    ) -> Self {
        Self(floors.into_iter().collect())
    }

    /// Floor of `user` in this channel; `None` if they do not see it.
    pub(crate) fn since(&self, channel: ChannelId, user: UserId) -> Option<HistoryFloor> {
        self.0.get(&(channel, user)).copied()
    }

    /// What must change for the floors to be those of whoever sees each
    /// channel in `sight`, and of nobody else. The guest of a voice channel does
    /// not see it (F110); nor does a member while `banned`.
    pub(crate) fn change_to(&self, sight: Sight<'_>, banned: &HashSet<UserId>) -> AccessChange {
        let people = sight.roles.everybody();
        let mut people: Vec<_> = people.filter(|(user, _)| !banned.contains(user)).collect();
        people.sort_by_key(|(user, _)| *user);
        let (mut gained, mut kept) = (Vec::new(), 0);
        for access in seen(sight, &people) {
            if self.0.contains_key(&access) {
                kept += 1;
            } else {
                gained.push(access);
            }
        }
        // Nearly always nobody: not worth a second pass.
        let lost = if kept == self.0.len() {
            Vec::new()
        } else {
            let seen: HashSet<_> = seen(sight, &people).collect();
            let known = self.0.keys().copied();
            known.filter(|access| !seen.contains(access)).collect()
        };
        AccessChange { gained, lost }
    }

    /// The floors after `change`, those gained being at `last`, the last
    /// message that exists.
    pub(crate) fn after(&self, change: &AccessChange, last: HistoryFloor) -> Self {
        let mut floors = self.0.clone();
        for access in &change.lost {
            floors.remove(access);
        }
        floors.extend(change.gained.iter().map(|access| (*access, last)));
        Self(floors)
    }
}

/// Who sees each channel, in the order of the channels then of `people`.
fn seen<'a>(
    sight: Sight<'a>,
    people: &'a [(UserId, Powers)],
) -> impl Iterator<Item = (ChannelId, UserId)> + 'a {
    let channels = sight.channels.iter();
    channels.flat_map(move |(channel, rules)| {
        let seers = people.iter();
        let seers = seers.filter(|(_, powers)| can_see_channel(*powers, &rules.policy));
        seers.map(move |(user, _)| (channel.id, *user))
    })
}

#[cfg(test)]
mod tests;
