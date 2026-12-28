//! Status and voice seat of the online sessions (F284 to F287): pure logic.
//! What each session sees is decided by `visibility`; this module keeps the
//! state and announces the changes to the other sessions.

use disvoice_protocol::{ChannelId, Role, ServerMessage, Status, UserId};

use super::super::scope::Scope;
use super::visibility::{self, Presence, Watcher};
use super::{Entry, Roster, deliver};
use crate::rights::SessionKey;

impl Roster {
    /// Announces a session just joined to the others, from what they saw
    /// of the session it replaced (`Hidden` when it replaced none): a
    /// member who appears is `user_connected`, one who disappears
    /// `user_disconnected`, a status shown that changes `status_changed`,
    /// and nothing when the others see the same as before.
    pub(crate) fn announce_join(&mut self, user_id: UserId, was: Presence) {
        let Some(entry) = self.entries.get(&user_id) else {
            return;
        };
        let now = entry.seen_by(Watcher::Other);
        if let Some(message) = visibility::announcement(&entry.session.user, was, now) {
            self.broadcast(Some(user_id), &message);
        }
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

    /// The voice task seated `user_id` in a voice channel, or freed their
    /// seat (F286): an invisible user appears before their `voice_joined`
    /// and disappears after their `voice_left`.
    pub(crate) fn set_in_voice(&mut self, user_id: UserId, in_voice: bool) {
        self.change(user_id, |entry| entry.in_voice = in_voice);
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
            let entry = self.entries.get(&key.user);
            entry.is_some_and(|entry| entry.serial == key.serial)
        };
        let present: Vec<UserId> = sessions
            .iter()
            .filter(current)
            .map(|key| key.user)
            .collect();
        let policies = &self.policies;
        deliver(&mut self.entries, |user, session| {
            let scope = Scope::Present { channel, user };
            (present.contains(&user) && policies.admits(user, session.viewer(), scope))
                .then(|| message.clone())
        });
    }

    /// Status of `target` as `watcher` sees it; `None` when `target` is
    /// offline or hidden from `watcher` (F286).
    pub(crate) fn status_seen(&self, target: UserId, watcher: UserId) -> Option<Status> {
        let entry = self.entries.get(&target)?;
        match entry.seen_by(Watcher::of(watcher, target)) {
            Presence::Hidden => None,
            Presence::Shown(status) => Some(status),
        }
    }

    /// Changes the role of an online user (F75): `role_changed` goes to
    /// them and to the sessions that see them, nobody else; an invisible
    /// user out of voice is told alone, as an offline user is told nobody.
    pub(crate) fn set_role(&mut self, user_id: UserId, role: Role) {
        let Some(entry) = self.entries.get_mut(&user_id) else {
            return;
        };
        entry.session.user.role = role;
        let (itself, other) = (
            entry.seen_by(Watcher::Itself),
            entry.seen_by(Watcher::Other),
        );
        let changed = ServerMessage::RoleChanged { user_id, role };
        deliver(&mut self.entries, |id, _| {
            let seen = match Watcher::of(id, user_id) {
                Watcher::Itself => itself,
                Watcher::Other => other,
            };
            (seen != Presence::Hidden).then(|| changed.clone())
        });
    }

    /// Applies `update` to the entry of `user_id`, if online, then tells
    /// the other sessions what changed for them.
    fn change(&mut self, user_id: UserId, update: impl FnOnce(&mut Entry)) {
        let Some(entry) = self.entries.get_mut(&user_id) else {
            return;
        };
        let before = entry.seen_by(Watcher::Other);
        update(entry);
        let after = entry.seen_by(Watcher::Other);
        let message = visibility::announcement(&entry.session.user, before, after);
        if let Some(message) = message {
            self.broadcast(Some(user_id), &message);
        }
    }
}

#[cfg(test)]
mod tests;
