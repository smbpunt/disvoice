//! Status and voice seat of the online sessions (F284 to F287): pure logic.
//! What each session sees is decided by `visibility`; this module keeps the
//! state and announces the changes to the other sessions.

use disvoice_protocol::{ChannelId, ServerMessage, Status, UserId};

use super::super::scope::Scope;
use super::stand::{Stand, deliver};
use super::visibility::Presence;
use super::{Entry, Roster};
use crate::rights::SessionKey;

impl Roster {
    /// Announces a session just joined to the others, from where they could see
    /// the session it replaced (`None` when it replaced none): a
    /// member who appears is `user_connected`, one who disappears
    /// `user_disconnected`, a status shown that changes `status_changed`,
    /// and nothing when the others see the same as before.
    pub(crate) fn announce_join(&mut self, user_id: UserId, was: Option<Stand>) {
        self.tell_others(user_id, was);
    }

    /// Status chosen by session `serial` of `user_id` (F284); ignored if
    /// that session was replaced or left. The status is never kept beyond
    /// the session: it lives in its entry only.
    pub(crate) fn set_status(&mut self, user_id: UserId, serial: u64, status: Status) {
        self.change(user_id, |entry| {
            if entry.serial == serial {
                entry.session.user.status = status;
            }
        });
    }

    /// The voice task seated `user_id` in this voice channel, or freed their
    /// seat (F286): an invisible user, or anyone for a visitor who sees this
    /// voice (F602), appears before their `voice_joined` and disappears after
    /// their `voice_left`.
    pub(crate) fn set_seat(&mut self, user_id: UserId, seat: Option<ChannelId>) {
        self.change(user_id, |entry| entry.seat = seat);
    }

    /// Tells `message` to these sessions, seated in `channel`, as long as they
    /// see it. A newer session of the same user is not in voice: it learns
    /// nothing.
    pub(crate) fn tell_present(
        &mut self,
        channel: ChannelId,
        sessions: &[SessionKey],
        message: &ServerMessage,
    ) {
        let current = |key: &&SessionKey| {
            let entry = self.entries.get(key.user);
            entry.is_some_and(|entry| entry.serial == key.serial)
        };
        let present: Vec<UserId> = sessions
            .iter()
            .filter(current)
            .map(|key| key.user)
            .collect();
        let policies = &self.policies;
        deliver(&mut self.entries, &self.policies, |user, session| {
            let scope = Scope::Present { channel, user };
            (present.contains(&user) && policies.admits(user, session.viewer(), scope))
                .then(|| message.clone())
        });
    }

    /// Status of `target` as `watcher` sees it; `None` when `target` is
    /// offline or hidden from `watcher` (F286).
    pub(crate) fn status_seen(&self, target: UserId, watcher: UserId) -> Option<Status> {
        let entry = self.entries.get(target)?;
        let reader = (watcher, self.viewer_of(watcher));
        match entry.stand().seen_by(&self.policies, reader).1 {
            Presence::Hidden => None,
            Presence::Shown(status) => Some(status),
        }
    }

    /// Applies `update` to the entry of `user_id`, if online, then tells
    /// the other sessions what changed for them.
    fn change(&mut self, user_id: UserId, update: impl FnOnce(&mut Entry)) {
        let was = self.entries.change(user_id, update);
        if let Some((was, _)) = was {
            self.tell_others(user_id, Some(was));
        }
    }

    /// Tells the others what changed for them of `user_id`, if online, who
    /// stood so before.
    fn tell_others(&mut self, user_id: UserId, was: Option<Stand>) {
        let Some(entry) = self.entries.get(user_id) else {
            return;
        };
        let (user, now) = (entry.session.user.clone(), entry.stand());
        self.tell_change(&user, (was, Some(now)));
    }
}

#[cfg(test)]
mod tests;
