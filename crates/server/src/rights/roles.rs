//! The roles of the server and who has them (F592 to F598), as the database
//! holds them at one instant. A set of roles is a `u64`, one bit per role, the
//! highest role first; each right of the server is the set of the roles that
//! give it, the descendants of a role included: they have the rights of their
//! parent. To decide is an `AND` between two numbers, and the reason is the
//! highest role left in it.
//!
//! What nobody knows has no right: an identity, a role or a kind that is not
//! there is in no set.

mod view;

use std::collections::{HashMap, HashSet};

use disvoice_protocol::{
    RoleColor, RoleId, RoleIds, RoleKind, RoleName, ServerRight, UserId, ValidationError,
};

use super::Powers;
use crate::channel_settings::RoleList;

/// Rights that a role gives by itself.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct OwnRights([bool; ServerRight::ALL.len()]);

impl OwnRights {
    /// These rights.
    pub(crate) fn of(rights: &[ServerRight]) -> Self {
        Self(ServerRight::ALL.map(|right| rights.contains(&right)))
    }

    /// Is this right among them?
    pub(crate) fn has(self, right: ServerRight) -> bool {
        self.iter().any(|own| own == right)
    }

    /// Those that are given, in the order of the settings of a role.
    pub(crate) fn iter(self) -> impl Iterator<Item = ServerRight> {
        let given = ServerRight::ALL.into_iter().zip(self.0);
        given.filter_map(|(right, given)| given.then_some(right))
    }
}

/// A role, as the database holds it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Role {
    /// Identifier.
    pub(crate) id: RoleId,
    /// Name.
    pub(crate) name: RoleName,
    /// Color.
    pub(crate) color: RoleColor,
    /// Built-in, or created by the admins.
    pub(crate) kind: RoleKind,
    /// Role whose rights it has too; `None` for a built-in one.
    pub(crate) parent: Option<RoleId>,
    /// Rights it gives by itself.
    pub(crate) rights: OwnRights,
}

/// Is `ancestor` the role `id` itself, or one whose rights it has? Follows
/// each parent once: a loop, which the writes refuse, would not hold it.
pub(crate) fn descends_from(list: &[Role], id: RoleId, ancestor: RoleId) -> bool {
    let mut current = Some(id);
    for _ in 0..=list.len() {
        match current {
            Some(role) if role == ancestor => return true,
            Some(role) => {
                current = list
                    .iter()
                    .find(|known| known.id == role)
                    .and_then(|known| known.parent);
            }
            None => return false,
        }
    }
    false
}

/// Set of roles: the bit `n` is the role of rank `n`, 0 being the highest.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub(super) struct RoleSet(u64);

impl RoleSet {
    /// No role.
    pub(super) const EMPTY: Self = Self(0);

    /// The role of this rank alone; nothing beyond the 64th, which the limit
    /// of 50 roles never reaches.
    fn single(rank: usize) -> Self {
        let bit = u32::try_from(rank).ok().and_then(|r| 1_u64.checked_shl(r));
        Self(bit.unwrap_or(0))
    }

    fn with(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    fn without(self, other: Self) -> Self {
        Self(self.0 & !other.0)
    }

    fn meets(self, other: Self) -> bool {
        self.0 & other.0 != 0
    }

    /// Has it every role of `other`?
    pub(super) fn contains(self, other: Self) -> bool {
        other.without(self).is_empty()
    }

    fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// Rank of the highest role of both sets.
    pub(super) fn highest_in(self, other: Self) -> Option<usize> {
        let both = self.0 & other.0;
        (both != 0).then(|| both.trailing_zeros() as usize)
    }

    /// Ranks of its roles, the highest first.
    fn ranks(self) -> impl Iterator<Item = usize> {
        (0..64).filter(move |rank| self.meets(Self::single(*rank)))
    }
}

/// The roles and who has them.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Roles {
    /// The highest first.
    list: Vec<Role>,
    /// The built-in roles; empty if one were missing.
    admin: RoleSet,
    everyone: RoleSet,
    visitor: RoleSet,
    /// Each role with its descendants, which have the rights it has.
    families: HashMap<RoleId, RoleSet>,
    /// Roles that give each right, in the order of `ServerRight::ALL`.
    giving: [RoleSet; ServerRight::ALL.len()],
    /// Roles of every known identity: those given to them, everybody's, and
    /// the visitors' if none was given.
    holders: HashMap<UserId, RoleSet>,
}

impl Roles {
    /// The roles `list`, the highest first, and the roles given to every known
    /// identity: one line per role, or a line without any.
    pub(crate) fn new(
        list: Vec<Role>,
        given: impl IntoIterator<Item = (UserId, Option<RoleId>)>,
    ) -> Self {
        let of_kind = |kind| {
            let ranks = list.iter().enumerate();
            ranks
                .filter(|(_, role)| role.kind == kind)
                .fold(RoleSet::default(), |set, (rank, _)| {
                    set.with(RoleSet::single(rank))
                })
        };
        let admin = of_kind(RoleKind::Admin);
        let everyone = of_kind(RoleKind::Everyone);
        let visitor = of_kind(RoleKind::Visitor);
        let families = families(&list);
        let giving = ServerRight::ALL.map(|right| {
            let sources = list.iter().filter(|role| role.rights.has(right));
            union(&families, sources.map(|role| role.id)).with(admin)
        });
        let ranks: HashMap<RoleId, RoleSet> = list
            .iter()
            .enumerate()
            .map(|(rank, role)| (role.id, RoleSet::single(rank)))
            .collect();
        let mut holders: HashMap<UserId, RoleSet> = HashMap::new();
        for (user, role) in given {
            let role = role.and_then(|id| ranks.get(&id)).copied();
            let held = holders.entry(user).or_default();
            *held = held.with(role.unwrap_or_default());
        }
        for held in holders.values_mut() {
            // Neither is ever given by hand (F593).
            let given = held.without(everyone.with(visitor));
            let implied = if given.is_empty() {
                everyone.with(visitor)
            } else {
                everyone
            };
            *held = given.with(implied);
        }
        Self {
            list,
            admin,
            everyone,
            visitor,
            families,
            giving,
            holders,
        }
    }

    /// Every role, the highest first.
    pub(crate) fn list(&self) -> &[Role] {
        &self.list
    }

    /// This role.
    pub(crate) fn role(&self, id: RoleId) -> Option<&Role> {
        self.list.iter().find(|role| role.id == id)
    }

    /// What this identity may do on the server; `None` if it is unknown.
    pub(crate) fn powers_of(&self, user: UserId) -> Option<Powers> {
        self.holders.get(&user).map(|held| self.powers_with(*held))
    }

    /// Every known identity, in any order, with what it may do.
    pub(crate) fn everybody(&self) -> impl Iterator<Item = (UserId, Powers)> {
        let holders = self.holders.iter();
        holders.map(|(user, held)| (*user, self.powers_with(*held)))
    }

    /// What someone may do whose only role is this one, with that of everybody
    /// (F610); `None` if it does not exist.
    pub(crate) fn powers_of_role(&self, role: RoleId) -> Option<Powers> {
        let rank = self.list.iter().position(|known| known.id == role)?;
        Some(self.powers_with(RoleSet::single(rank).with(self.everyone)))
    }

    fn powers_with(&self, held: RoleSet) -> Powers {
        let highest = |set: RoleSet| Some(self.list.get(held.highest_in(set)?)?.id);
        Powers {
            held,
            admin: highest(self.admin),
            everyone: highest(self.everyone),
            rights: self.giving.map(highest),
        }
    }

    /// Everyone that a list of roles allows: those roles and their descendants,
    /// and the admins, whom no list stops (F604).
    pub(super) fn covered(&self, list: &RoleList) -> RoleSet {
        union(&self.families, list.ids().iter().copied()).with(self.admin)
    }

    /// The roles of a list that exist, alone.
    pub(super) fn named(&self, list: &RoleList) -> RoleSet {
        let ranked = self.list.iter().enumerate();
        let named = ranked.filter(|(_, role)| list.ids().contains(&role.id));
        named.fold(RoleSet::EMPTY, |set, (rank, _)| {
            set.with(RoleSet::single(rank))
        })
    }

    /// The role of this rank.
    pub(super) fn ranked(&self, rank: usize) -> Option<&Role> {
        self.list.get(rank)
    }

    /// The roles of this set, from the highest, without that of the admins: no
    /// list stops them, and none names them.
    pub(super) fn ids_in(&self, set: RoleSet) -> Result<RoleIds, ValidationError> {
        let ranks = set.without(self.admin).ranks();
        let roles = ranks.filter_map(|rank| self.list.get(rank));
        RoleIds::new(roles.map(|role| role.id).collect())
    }

    /// How many known identities were given this role (F596).
    pub(crate) fn holders_of(&self, role: RoleId) -> usize {
        let users = self.holders.keys();
        users.filter(|user| self.holds(**user, role)).count()
    }

    /// One identity for each set of roles that some have, in `self` and in
    /// `after`: whoever has the same ones may do the same things.
    pub(super) fn kinds_of_holders(&self, after: &Self) -> Vec<UserId> {
        let mut seen = HashSet::new();
        let holders = self.holders.iter();
        let kinds = holders.filter(|(user, held)| seen.insert((**held, after.holders.get(*user))));
        kinds.map(|(user, _)| *user).collect()
    }

    /// Is the role of everybody in this set?
    pub(super) fn has_everybody(&self, set: RoleSet) -> bool {
        !self.everyone.is_empty() && set.contains(self.everyone)
    }

    /// Are the roles the same, in the same order? A [`RoleSet`] of one is then
    /// one of the other.
    pub(crate) fn ranked_like(&self, other: &Self) -> bool {
        let ids = |roles: &Self| roles.list.iter().map(|role| role.id).collect::<Vec<_>>();
        ids(self) == ids(other)
    }

    /// Does this identity have this role, by hand or not?
    pub(crate) fn holds(&self, user: UserId, role: RoleId) -> bool {
        let rank = self.list.iter().position(|known| known.id == role);
        let held = self.holders.get(&user);
        rank.zip(held)
            .is_some_and(|(rank, held)| held.meets(RoleSet::single(rank)))
    }

    /// Does this role give this right, by itself or through its parents?
    pub(super) fn gives(&self, role: RoleId, right: ServerRight) -> bool {
        let rank = self.list.iter().position(|known| known.id == role);
        let giving = ServerRight::ALL.into_iter().zip(self.giving);
        giving
            .filter(|(known, _)| *known == right)
            .any(|(_, giving)| rank.is_some_and(|rank| giving.meets(RoleSet::single(rank))))
    }

    /// Does this identity read the roles as in `before`? What it may not read,
    /// such as the rights of a role, is not told to have changed.
    pub(crate) fn reads_like(&self, before: &Self, user: UserId) -> bool {
        self.view_for(user).ok() == before.view_for(user).ok()
    }

    /// Was this identity given no role (F593)?
    pub(crate) fn is_visitor(&self, user: UserId) -> bool {
        let held = self.holders.get(&user);
        held.is_some_and(|held| held.meets(self.visitor))
    }
}

/// Each role of `list` with all that descend from it.
fn families(list: &[Role]) -> HashMap<RoleId, RoleSet> {
    let parents: HashMap<RoleId, Option<RoleId>> =
        list.iter().map(|role| (role.id, role.parent)).collect();
    let mut families: HashMap<RoleId, RoleSet> = HashMap::new();
    for (rank, role) in list.iter().enumerate() {
        let mut ancestor = Some(role.id);
        // Each parent once: a loop, which the writes refuse, would not hold it.
        for _ in 0..=list.len() {
            let Some(id) = ancestor else { break };
            let family = families.entry(id).or_default();
            *family = family.with(RoleSet::single(rank));
            ancestor = parents.get(&id).copied().flatten();
        }
    }
    families
}

/// These roles and their descendants; one that does not exist adds nothing.
fn union(families: &HashMap<RoleId, RoleSet>, roles: impl Iterator<Item = RoleId>) -> RoleSet {
    roles
        .filter_map(|id| families.get(&id))
        .fold(RoleSet::default(), |set, family| set.with(*family))
}

#[cfg(test)]
pub(crate) mod fixtures;
#[cfg(test)]
mod tests;
