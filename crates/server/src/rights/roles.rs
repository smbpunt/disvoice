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

use std::collections::HashMap;

use disvoice_protocol::{RoleColor, RoleId, RoleKind, RoleName, ServerRight, UserId};

use super::Powers;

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
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct RoleSet(u64);

impl RoleSet {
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

    fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// Rank of the highest role of both sets.
    fn highest_in(self, other: Self) -> Option<usize> {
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
        let giving = ServerRight::ALL.map(|right| giving(&list, right).with(admin));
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
        let held = *self.holders.get(&user)?;
        let highest = |set: RoleSet| Some(self.list.get(held.highest_in(set)?)?.id);
        Some(Powers {
            admin: highest(self.admin),
            everyone: highest(self.everyone),
            rights: self.giving.map(highest),
        })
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

    /// Members who may do something on the server that they could not in
    /// `before`, or the reverse. Newcomers are not among them.
    pub(crate) fn other_rights_than(&self, before: &Self) -> Vec<UserId> {
        let changed = self.holders.keys().filter(|user| {
            let powers = before.powers_of(**user).zip(self.powers_of(**user));
            powers.is_some_and(|(before, now)| !now.allows_like(before))
        });
        changed.copied().collect()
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

/// Roles of `list` that give `right`: those that have it, and all that descend
/// from them.
fn giving(list: &[Role], right: ServerRight) -> RoleSet {
    let source = |id| {
        list.iter()
            .any(|role| role.rights.has(right) && descends_from(list, id, role.id))
    };
    let ranks = list.iter().enumerate().filter(|(_, role)| source(role.id));
    ranks.fold(RoleSet::default(), |set, (rank, _)| {
        set.with(RoleSet::single(rank))
    })
}

#[cfg(test)]
pub(crate) mod fixtures;
#[cfg(test)]
mod tests;
