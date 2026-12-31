//! New rights (F74, F75): the registry takes a table whole, then tells each
//! session what changed for it, already filtered by this table.

use std::sync::Arc;

use disvoice_protocol::{DisconnectReason, Role, ServerMessage, UserId};

use super::visibility::{Presence, Watcher};
use super::{Roster, deliver};
use crate::hub::Repeated;
use crate::rights::{self, Action, Denied, RightsRevision, RightsTable};

impl Roster {
    /// Role of this identity, connected or not; `None` if it is unknown.
    pub(crate) fn role_of(&self, user: UserId) -> Option<Role> {
        self.rights.role_of(user)
    }

    /// Number of the rights applied.
    pub(crate) fn rights_revision(&self) -> RightsRevision {
        self.rights.revision()
    }

    /// Applies a table: roles and channels change together, then
    /// `layout_changed` and `role_changed` say what did. An older table is
    /// ignored. A session whose identity it does not know is closed: it has no
    /// right left.
    pub(crate) fn follow(&mut self, table: Arc<RightsTable>) {
        if table.revision() <= self.rights.revision() {
            return;
        }
        let before = std::mem::replace(&mut self.rights, table);
        self.policies.update(self.rights.layout());
        let (mut changed, mut unknown) = (Vec::new(), Vec::new());
        for user in self.online() {
            let role = self.rights.role_of(user);
            match (role, self.entries.get_mut(user)) {
                (Some(role), Some(entry)) if entry.session.user.role != role => {
                    entry.session.user.role = role;
                    changed.push((user, role));
                }
                (None, Some(_)) => unknown.push(user),
                (Some(_), _) | (None, None) => {}
            }
        }
        for user in unknown {
            self.close(user);
        }
        if before.layout() != self.rights.layout() {
            self.announce_layout();
        }
        for (user, role) in changed {
            self.announce_role(user, role);
        }
    }

    /// Disconnects `user` for `by`, if they may; `false` if `user` is offline.
    pub(crate) fn kick(&mut self, by: UserId, user: UserId) -> Result<bool, Denied> {
        self.rights.authorize(by, Action::Moderate)?;
        Ok(self.disconnect(user, DisconnectReason::Kicked))
    }

    /// Tells again what a change without effect asked for.
    pub(crate) fn repeat(&mut self, repeated: Repeated) {
        match repeated {
            Repeated::Layout => self.announce_layout(),
            Repeated::Role(user) => {
                if let Some(role) = self.role_of(user) {
                    self.announce_role(user, role);
                }
            }
        }
    }

    /// Online users, by ascending identifier.
    fn online(&self) -> Vec<UserId> {
        let mut users: Vec<UserId> = self.entries.iter().map(|(user, _)| *user).collect();
        users.sort();
        users
    }

    /// `layout_changed` to each session, with only the channels it sees.
    fn announce_layout(&mut self) {
        let layout = self.rights.layout();
        deliver(&mut self.entries, |_, session| {
            let visible = rights::visible_layout(session.viewer(), layout);
            Some(ServerMessage::LayoutChanged {
                categories: visible.categories,
                channels: visible.channels,
            })
        });
    }

    /// `role_changed` (F75) to this online user and to the sessions that see
    /// them, nobody else; an invisible user out of voice is told alone, as an
    /// offline user is told nobody.
    fn announce_role(&mut self, user_id: UserId, role: Role) {
        let Some(entry) = self.entries.get(user_id) else {
            return;
        };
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
}

#[cfg(test)]
mod tests;
