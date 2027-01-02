//! The roles as an admin sets them (F592, F593): their order, their parents,
//! and which one gives a right. Only to show them and to offer what the server
//! takes; what I may do myself is read in `rights.rs`. And the one role that
//! gives a nickname its color (F617).

use disvoice_protocol::{
    Access, RoleId, RoleInfo, RoleKind, RoleSettings, ServerRight, Standing, UserId,
};

use super::ServerState;

/// The roles of a server and their settings.
#[derive(Clone, Copy)]
pub(crate) struct Roles<'a> {
    /// The highest first.
    list: &'a [RoleInfo],
    /// Empty for whoever is not an admin.
    settings: &'a [RoleSettings],
}

/// What makes a role what it is on screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Nature {
    /// Has every right; stays at the top.
    Admin,
    /// Whoever was given no role; no right of its own.
    Visitor,
    /// Has a parent, moves, can be deleted.
    Created,
    /// Everybody has it; stays at the bottom.
    Everyone,
}

/// Where a right of a role comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Source<'a> {
    /// The role does not have it.
    None,
    /// The role gives it by itself.
    Own,
    /// One of the roles whose rights it has too, the nearest.
    From(&'a RoleInfo),
}

impl ServerState {
    /// The roles, with the settings that only an admin is told.
    pub(crate) fn roles(&self) -> Roles<'_> {
        let settings: &[RoleSettings] = match &self.roles.access {
            Access::Admin { settings } => settings.as_slice(),
            Access::Member { .. } | Access::Unknown => &[],
        };
        Roles {
            list: self.roles.list.as_slice(),
            settings,
        }
    }

    /// The role a member shows, the highest of theirs (F617): as the online
    /// list says, otherwise as last told or seen during the session. `None` for
    /// someone away of whom the server said nothing.
    pub(crate) fn shown_role(&self, user: UserId) -> Option<&RoleInfo> {
        let roles = self.roles();
        match self.online_user(user) {
            Some(online) => roles.shown(&online.standing),
            None => roles.get(self.renamed.role_of(user)?),
        }
    }
}

/// What this role is.
pub(crate) fn nature(role: &RoleInfo) -> Nature {
    match role.kind {
        RoleKind::Admin => Nature::Admin,
        RoleKind::Visitor => Nature::Visitor,
        RoleKind::Custom => Nature::Created,
        RoleKind::Everyone => Nature::Everyone,
    }
}

impl<'a> Roles<'a> {
    /// Every role, the highest first.
    pub(crate) fn all(self) -> &'a [RoleInfo] {
        self.list
    }

    pub(crate) fn get(self, id: RoleId) -> Option<&'a RoleInfo> {
        self.list.iter().find(|role| role.id == id)
    }

    /// Does the server still have this role? One of a kind this version does not
    /// know is not among the roles read (F622), but its settings are.
    pub(crate) fn exists(self, id: RoleId) -> bool {
        self.get(id).is_some() || self.settings(id).is_some()
    }

    /// Those of this nature, the highest first.
    pub(crate) fn of(self, wanted: Nature) -> impl Iterator<Item = &'a RoleInfo> {
        self.list.iter().filter(move |role| nature(role) == wanted)
    }

    /// Those of someone, the highest first; that of the visitors for whoever
    /// was given none. One deleted since is not there.
    pub(crate) fn held(self, standing: &Standing) -> impl Iterator<Item = &'a RoleInfo> {
        let held = standing.roles.as_slice();
        self.list.iter().filter(move |role| held.contains(&role.id))
    }

    /// The highest of someone's, in the order of now; that of the visitors once
    /// all of theirs are deleted.
    fn shown(self, standing: &Standing) -> Option<&'a RoleInfo> {
        let highest = self.held(standing).next();
        highest.or_else(|| self.of(Nature::Visitor).next())
    }

    /// Was this someone given no role?
    pub(crate) fn is_visitor(self, standing: &Standing) -> bool {
        self.held(standing)
            .any(|role| nature(role) == Nature::Visitor)
    }

    fn settings(self, id: RoleId) -> Option<&'a RoleSettings> {
        self.settings.iter().find(|settings| settings.role_id == id)
    }

    /// The role whose rights this one has too.
    pub(crate) fn parent(self, id: RoleId) -> Option<&'a RoleInfo> {
        self.get(self.settings(id)?.parent_id?)
    }

    /// Its parent, the parent of that one and so on. A loop, which the server
    /// refuses, would end too.
    fn ancestors(self, id: RoleId) -> impl Iterator<Item = &'a RoleInfo> {
        std::iter::successors(self.parent(id), move |role| self.parent(role.id))
            .take(self.list.len())
    }

    /// The one among `listed` whose rights this role has too, the nearest.
    pub(crate) fn listed_above(self, id: RoleId, listed: &[RoleId]) -> Option<&'a RoleInfo> {
        self.ancestors(id).find(|role| listed.contains(&role.id))
    }

    /// How many roles have the rights of this one too.
    pub(crate) fn count_below(self, id: RoleId) -> usize {
        let below = |role: &&RoleInfo| self.listed_above(role.id, &[id]).is_some();
        self.list.iter().filter(below).count()
    }

    /// The parents offered: neither Admin nor the visitors (X194), and for a
    /// role that exists, neither itself nor what descends from it.
    pub(crate) fn parents_for(self, child: Option<RoleId>) -> impl Iterator<Item = &'a RoleInfo> {
        self.list.iter().filter(move |role| {
            let takes_children = matches!(nature(role), Nature::Created | Nature::Everyone);
            let loops = child.is_some_and(|child| {
                role.id == child || self.ancestors(role.id).any(|above| above.id == child)
            });
            takes_children && !loops
        })
    }

    /// Where this right of `id` comes from: a right that a parent gives counts
    /// as its own, whatever the role gives by itself.
    pub(crate) fn source(self, id: RoleId, right: ServerRight) -> Source<'a> {
        let gives = |id| {
            let settings = self.settings(id);
            settings.is_some_and(|settings| settings.rights.as_slice().contains(&right))
        };
        match self.ancestors(id).find(|role| gives(role.id)) {
            Some(role) => Source::From(role),
            None if gives(id) => Source::Own,
            None => Source::None,
        }
    }
}
