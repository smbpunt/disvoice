//! New rights (F74, F75): the registry takes a table whole, then tells each
//! session what changed for it, already filtered by this table.

use std::collections::HashMap;
use std::sync::Arc;

use disvoice_protocol::{
    ChangedMembers, DisconnectReason, MAX_CHANGED_MEMBERS, MemberStanding, RoleEvent,
    ServerMessage, SettingsEvent, Standing, UserId,
};

use super::{Roster, deliver};
use crate::hub::Repeated;
use crate::rights::{self, Denied, Gesture, Powers, RightsRevision, RightsTable, VisibleLayout};

impl Roster {
    /// What this identity may do, connected or not, and the roles that the
    /// others read; `None` if it is unknown.
    pub(crate) fn standing_of(&self, user: UserId) -> Option<(Powers, Standing)> {
        let powers = self.rights.powers_of(user)?;
        Some((powers, self.rights.roles().standing_of(user)?))
    }

    /// Number of the rights applied.
    pub(crate) fn rights_revision(&self) -> RightsRevision {
        self.rights.revision()
    }

    /// Applies a table: roles and channels change together, then
    /// `layout_changed`, `settings_changed`, `roles_changed` and
    /// `member_roles_changed` say what did, each to those for whom something is
    /// not what it was. An older table is ignored. A session whose identity it does not
    /// know is closed: it has no right left.
    pub(crate) fn follow(&mut self, table: Arc<RightsTable>) {
        if table.revision() <= self.rights.revision() {
            return;
        }
        let seen = self.visible_layouts();
        let before = std::mem::replace(&mut self.rights, table);
        self.policies.update(&before, &self.rights);
        for user in self.online() {
            match (self.standing_of(user), self.entries.get_mut(user)) {
                (Some((powers, standing)), Some(entry)) => {
                    entry.session.powers = powers;
                    entry.session.user.standing = standing;
                }
                (None, Some(_)) => {
                    self.close(user);
                }
                (_, None) => {}
            }
        }
        self.announce_layout(|user, layout| seen.get(&user) != Some(layout));
        self.announce_settings(&before);
        if before.roles() != self.rights.roles() {
            self.announce_roles(&before);
        }
    }

    /// Disconnects `user` for `by`, if they may; `false` if `user` is offline.
    pub(crate) fn kick(&mut self, by: UserId, user: UserId) -> Result<bool, Denied> {
        self.rights.roles().act_on(by, user, Gesture::Kick)?;
        Ok(self.disconnect(user, DisconnectReason::Kicked))
    }

    /// Tells again what a change without effect asked for.
    pub(crate) fn repeat(&mut self, repeated: Repeated) {
        match repeated {
            Repeated::Layout => self.announce_layout(|_, _| true),
            Repeated::Role(user) => {
                let standing = self.rights.roles().standing_of(user);
                let member = standing.map(|standing| MemberStanding {
                    user_id: user,
                    standing,
                });
                self.announce_standings(member.as_slice());
            }
        }
    }

    /// Online users, by ascending identifier.
    fn online(&self) -> Vec<UserId> {
        let mut users: Vec<UserId> = self.entries.iter().map(|(user, _)| *user).collect();
        users.sort();
        users
    }

    /// What each session sees of the channels now.
    fn visible_layouts(&self) -> HashMap<UserId, VisibleLayout> {
        let channels = self.rights.channels();
        let sessions = self.entries.iter();
        let seen = sessions.map(|(user, entry)| {
            let layout = rights::visible_layout(entry.session.viewer(), channels);
            (*user, layout)
        });
        seen.collect()
    }

    /// `layout_changed` to each session for which `concerns` says so, with only
    /// the channels it sees and what it may do there.
    fn announce_layout(&mut self, concerns: impl Fn(UserId, &VisibleLayout) -> bool) {
        let rights = Arc::clone(&self.rights);
        deliver(&mut self.entries, |user, session| {
            let visible = rights::visible_layout(session.viewer(), rights.channels());
            concerns(user, &visible).then_some(ServerMessage::LayoutChanged {
                categories: visible.categories,
                channels: visible.channels,
            })
        });
    }

    /// `settings_changed` to those who read the settings of the channels, if one
    /// is not what it was: nothing in it says which (F611).
    fn announce_settings(&mut self, before: &RightsTable) {
        let (old, now) = (before.channels().layout(), self.rights.channels().layout());
        if old.is_set_like(now) {
            return;
        }
        deliver(&mut self.entries, |_, session| {
            rights::sees_settings(session.powers)
                .then_some(ServerMessage::Settings(SettingsEvent::SettingsChanged))
        });
    }

    /// `roles_changed` to each session that no longer reads the roles, or what
    /// it may do, as in `before`; then `member_roles_changed` for the members
    /// whose roles are not what they were.
    fn announce_roles(&mut self, before: &RightsTable) {
        let rights = Arc::clone(&self.rights);
        let (old, now) = (before.roles(), rights.roles());
        deliver(&mut self.entries, |user, _| {
            if now.reads_like(old, user) {
                return None;
            }
            // The database refuses what the protocol would.
            let roles = now.view_for(user).inspect_err(|error| {
                tracing::error!("roles not told to {user}: {error}");
            });
            let roles = roles.ok()?;
            Some(ServerMessage::Roles(RoleEvent::RolesChanged { roles }))
        });
        self.announce_standings(&now.changed_since(old));
    }

    /// `member_roles_changed` to everyone, whether these members are connected,
    /// away or invisible: nothing in it tells which (F594).
    fn announce_standings(&mut self, members: &[MemberStanding]) {
        for some in members.chunks(MAX_CHANGED_MEMBERS) {
            match ChangedMembers::new(some.to_vec()) {
                Ok(members) => {
                    let changed = RoleEvent::MemberRolesChanged { members };
                    self.broadcast(None, &ServerMessage::Roles(changed));
                }
                Err(error) => tracing::error!("roles of members not told: {error}"),
            }
        }
    }
}

#[cfg(test)]
mod tests;
