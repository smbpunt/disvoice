//! What someone may do on the server, and why: a decision always carries the
//! role that gives the right, or what is missing.

use disvoice_protocol::{ChannelAction, Protection, RoleId, ServerRight};

use super::channels::Listed;
#[cfg(test)]
use super::fixtures;
use super::roles::RoleSet;
use crate::channel_settings::Level;

/// Why something is allowed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Why {
    /// Thanks to this role, the highest of those that give the right.
    Role(RoleId),
    /// Thanks to the role of this rank, the highest of those one has in the
    /// list of the channel, by itself or through its parents (F604).
    Listed {
        /// Rank of the role, 0 being the highest.
        rank: usize,
        /// Where the list is set.
        level: Level,
    },
    /// One was moved into this voice without seeing it, and speaks there (F110).
    Moved,
    /// It is one's own message, video or profile.
    Own,
    /// One takes part in the conversation, where no role counts.
    Participant,
}

/// Why something is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum WhyNot {
    /// The identity that asks is unknown: it has no right at all.
    UnknownIdentity,
    /// No role gives this right.
    Right(ServerRight),
    /// Neither of these two rights.
    Either(ServerRight, ServerRight),
    /// No role of theirs is in the list of the channel for this (F604).
    NotListed {
        /// What was asked.
        action: ChannelAction,
        /// Where the list is set.
        level: Level,
    },
    /// Music and videos are switched off for the server (F542).
    SwitchedOff,
    /// For the admins only.
    AdminsOnly,
    /// Nobody may, admins included.
    Nobody,
    /// Nobody does it to themselves.
    Oneself,
    /// Kicking or banning oneself.
    LosingOneself,
    /// One is only invited to the voice of this channel (F110).
    Guest,
    /// Only on what is one's own.
    NotOwn,
    /// The target is protected from whoever is not an admin (F594, F598).
    Protected(Protection),
    /// Nobody known has this identifier.
    UnknownTarget,
    /// The target is in no voice channel that one sees.
    NotInVoice,
    /// No such role.
    UnknownRole,
    /// The roles of the visitors and of everybody are never given.
    NeverGiven,
    /// The role gives this right, which one does not have (F594).
    Stronger(ServerRight),
}

/// A decision and its reason.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Decision {
    /// Allowed, for this reason.
    Allowed(Why),
    /// Refused, for this reason.
    Denied(WhyNot),
}

impl Decision {
    /// Is it allowed?
    pub(crate) fn is_allowed(self) -> bool {
        match self {
            Self::Allowed(_) => true,
            Self::Denied(_) => false,
        }
    }

    /// This one if it is allowed, otherwise `other`.
    pub(super) fn or(self, other: Self) -> Self {
        if self.is_allowed() { self } else { other }
    }
}

/// What someone may do on the server: for each right, the highest of their
/// roles that gives it. Read with the rest of the rights (`Roles`), never kept
/// apart from them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Powers {
    /// Every role they have, that of everybody included.
    pub(super) held: RoleSet,
    /// Their admin role, which gives everything.
    pub(super) admin: Option<RoleId>,
    /// The role of everybody.
    pub(super) everyone: Option<RoleId>,
    /// In the order of `ServerRight::ALL`.
    pub(super) rights: [Option<RoleId>; ServerRight::ALL.len()],
}

fn thanks_to(role: Option<RoleId>, missing: WhyNot) -> Decision {
    match role {
        Some(role) => Decision::Allowed(Why::Role(role)),
        None => Decision::Denied(missing),
    }
}

impl Powers {
    /// Those of nobody: no right, not even that of everybody.
    pub(crate) const NONE: Self = Self {
        held: RoleSet::EMPTY,
        admin: None,
        everyone: None,
        rights: [None; ServerRight::ALL.len()],
    };

    /// Are they an admin?
    pub(crate) fn is_admin(self) -> bool {
        self.admin.is_some()
    }

    /// Do they have this right?
    pub(crate) fn has(self, right: ServerRight) -> bool {
        self.server(right).is_allowed()
    }

    /// Does it all come to the same as `other`, whatever the roles behind it?
    pub(crate) fn allows_like(self, other: Self) -> bool {
        self.is_admin() == other.is_admin()
            && self.everyone.is_some() == other.everyone.is_some()
            && ServerRight::ALL
                .into_iter()
                .all(|right| self.has(right) == other.has(right))
    }

    /// A right on the server (F598).
    pub(super) fn server(self, right: ServerRight) -> Decision {
        let given = ServerRight::ALL.into_iter().zip(self.rights);
        let role = given.filter(|(known, _)| *known == right);
        let role = role.filter_map(|(_, role)| role).next();
        thanks_to(role, WhyNot::Right(right))
    }

    /// One of these two rights.
    pub(super) fn either(self, first: ServerRight, second: ServerRight) -> Decision {
        let neither = Decision::Denied(WhyNot::Either(first, second));
        self.server(first).or(self.server(second)).or(neither)
    }

    /// What is for the admins alone.
    pub(super) fn admins_only(self) -> Decision {
        thanks_to(self.admin, WhyNot::AdminsOnly)
    }

    /// What a list of roles allows in a channel (F604).
    pub(super) fn listed(self, action: ChannelAction, list: Listed) -> Decision {
        let level = list.level;
        if self.everyone.is_none() {
            return Decision::Denied(WhyNot::UnknownIdentity);
        }
        match list.roles.highest_in(self.held) {
            Some(rank) => Decision::Allowed(Why::Listed { rank, level }),
            None => Decision::Denied(WhyNot::NotListed { action, level }),
        }
    }
}

#[cfg(test)]
impl Powers {
    /// An admin.
    pub(crate) fn admin() -> Self {
        fixtures::powers(fixtures::Rank::Admin)
    }

    /// Someone who has the role of a member and no other.
    pub(crate) fn member() -> Self {
        fixtures::powers(fixtures::Rank::Member)
    }

    /// Someone whose only right on the server is this one.
    pub(crate) fn with(right: ServerRight) -> Self {
        fixtures::powers(fixtures::Rank::With(right))
    }
}
