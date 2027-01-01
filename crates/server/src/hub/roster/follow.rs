//! New rights (F74, F75): the registry takes a table whole, then tells each
//! session what changed for it, already filtered by this table.

use std::collections::HashMap;
use std::sync::Arc;

use disvoice_protocol::{
    ChangedMembers, ChannelId, DisconnectReason, MAX_CHANGED_MEMBERS, MemberEvent, MemberStanding,
    RoleEvent, ServerMessage, SettingsEvent, Standing, UserId,
};

use super::{Roster, deliver};
use crate::hub::Repeated;
use crate::hub::scope::{MembersNews, Person, Scope};
use crate::rights::{
    self, Acquaintance, Denied, Gesture, Met, Powers, RightsRevision, RightsTable, Roles,
    VisibleLayout, is_staff,
};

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
        // While those who saw them can still be told.
        for user in self.online() {
            if table.powers_of(user).is_none() {
                self.close(user);
            }
        }
        let seen = self.visible_layouts();
        let online = self.online().into_iter();
        let around = online.map(|user| (user, self.surroundings(user)));
        let around: Vec<_> = around.collect();
        let before = std::mem::replace(&mut self.rights, table);
        self.policies.update(&before, &self.rights);
        for user in self.online() {
            let standing = self.standing_of(user);
            if let Some(((powers, standing), entry)) = standing.zip(self.entries.get_mut(user)) {
                entry.session.powers = powers;
                entry.session.user.standing = standing;
            }
        }
        self.announce_layout(|user, layout| seen.get(&user) != Some(layout));
        self.announce_settings(&before);
        let same_roles = before.roles() == self.rights.roles();
        if !same_roles {
            self.announce_roles(&before);
        }
        for (user, around) in &around {
            self.tell_surroundings(*user, around);
        }
        if !same_roles {
            self.announce_standings(&before);
        }
    }

    /// Disconnects `user`, met so, for `by`, if they may; `false` if `user` is
    /// offline.
    pub(crate) fn kick(&mut self, by: UserId, user: (UserId, Met)) -> Result<bool, Denied> {
        self.rights.roles().act_on(by, user, Gesture::Kick)?;
        let user = user.0;
        Ok(self.disconnect(user, DisconnectReason::Kicked))
    }

    /// Tells again what a change without effect asked for.
    pub(crate) fn repeat(&mut self, repeated: Repeated) {
        match repeated {
            Repeated::Layout => self.announce_layout(|_, _| true),
            Repeated::Role(user) => {
                let roles = self.rights.shared_roles();
                let member = Moved::now(&roles, user);
                self.tell_standings(member.as_slice());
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
        deliver(&mut self.entries, &self.policies, |user, session| {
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
        deliver(&mut self.entries, &self.policies, |_, session| {
            rights::sees_settings(session.powers)
                .then_some(ServerMessage::Settings(SettingsEvent::SettingsChanged))
        });
    }

    /// `roles_changed` to each session that no longer reads the roles, or what
    /// it may do, as in `before`.
    fn announce_roles(&mut self, before: &RightsTable) {
        let rights = Arc::clone(&self.rights);
        let (old, now) = (before.roles(), rights.roles());
        deliver(&mut self.entries, &self.policies, |user, _| {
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
    }

    /// Tells each session of the members whose roles are not those of `before`,
    /// as far as it knows them; whoever lists the members without seeing them
    /// learns that their list changed with the staff.
    fn announce_standings(&mut self, before: &RightsTable) {
        let now = Arc::clone(&self.rights);
        let moved = now.roles().moved_since(before.roles());
        let moved = moved.into_iter().filter_map(|user| {
            Some(Moved {
                before: Role::of(before.roles(), user),
                ..Moved::now(now.roles(), user)?
            })
        });
        let moved: Vec<Moved> = moved.collect();
        self.tell_standings(&moved);
        if moved.iter().any(Moved::joins_or_leaves_the_staff) {
            let message = ServerMessage::Members(MemberEvent::MembersChanged);
            self.broadcast_to(Scope::Members(MembersNews::Staff), &message);
        }
    }

    /// `member_roles_changed` to those who know these members, whether they are
    /// connected, away or invisible: nothing in it tells which (F594). Whoever
    /// only reads them learns the role shown with their name (F602).
    fn tell_standings(&mut self, members: &[Moved]) {
        let (rights, policies) = (Arc::clone(&self.rights), &self.policies);
        for some in members.chunks(MAX_CHANGED_MEMBERS) {
            let seats: Vec<Option<ChannelId>> = some
                .iter()
                .map(|member| self.entries.get(member.user)?.seat)
                .collect();
            deliver(&mut self.entries, policies, |reader, session| {
                let reader = (reader, session.viewer());
                let told = some.iter().zip(&seats).filter_map(|(member, seat)| {
                    let person = Person {
                        user: member.user,
                        seat: *seat,
                    };
                    let traces = rights.traces_of(member.user);
                    member.told_to(|powers| {
                        policies.acquaintance_of(reader, (person, powers), traces)
                    })
                });
                let members: Vec<MemberStanding> = told.collect();
                // Never more than the protocol takes: as many as the chunk.
                let members = ChangedMembers::new(members).ok()?;
                let changed = RoleEvent::MemberRolesChanged { members };
                Some(ServerMessage::Roles(changed))
            });
        }
    }
}

/// What the roles make of a member.
#[derive(Debug, Clone)]
struct Role {
    powers: Powers,
    standing: Standing,
}

impl Role {
    fn of(roles: &Roles, user: UserId) -> Option<Self> {
        Some(Self {
            powers: roles.powers_of(user)?,
            standing: roles.standing_of(user)?,
        })
    }
}

/// A member whose roles are told.
struct Moved {
    user: UserId,
    /// What they were; `None`: told whatever it was.
    before: Option<Role>,
    now: Role,
}

impl Moved {
    fn now(roles: &Roles, user: UserId) -> Option<Self> {
        Some(Self {
            user,
            before: None,
            now: Role::of(roles, user)?,
        })
    }

    fn joins_or_leaves_the_staff(&self) -> bool {
        let before = self.before.as_ref();
        before.is_some_and(|before| is_staff(before.powers) != is_staff(self.now.powers))
    }

    /// What a session learns of it, which `knows` someone who may do this so;
    /// `None` if nothing that it read has changed.
    fn told_to(&self, knows: impl Fn(Powers) -> Acquaintance) -> Option<MemberStanding> {
        let read = |role: &Role| knows(role.powers).standing(&role.standing);
        let standing = read(&self.now)?;
        let before = self.before.as_ref().and_then(read);
        (before.as_ref() != Some(&standing)).then_some(MemberStanding {
            user_id: self.user,
            standing,
        })
    }
}

#[cfg(test)]
mod tests;
