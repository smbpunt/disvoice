//! What a reader learns of someone (F602): the only place that decides it, for
//! the state of a connection, the announcements, the answers and the pictures.
//! Whoever may see the members knows everybody; the others know themselves,
//! the staff, and the name of those they come across.

use std::collections::{BTreeSet, HashSet};

use disvoice_protocol::{
    ChannelId, HeldRoles, MessageId, Protections, ServerRight, Standing, UserId,
};

use super::{ChannelPolicy, Powers, Viewer, can_read_message};

/// What a reader learns of someone, from the least to the most.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Acquaintance {
    /// Nothing: asked about, they answer like someone who does not exist.
    Stranger,
    /// Their name, their picture and the role their messages show: an author
    /// that the reader reads, or someone of one of their conversations.
    Named,
    /// The same, and that they are in a voice channel that the reader sees,
    /// without their real status.
    Present,
    /// Everything: status, card, roles, comings and goings.
    Known,
}

impl Acquaintance {
    /// Does the reader know their name and their picture?
    pub(crate) fn is_named(self) -> bool {
        self >= Self::Named
    }

    /// Does the reader see them, in the list or in voice? Only then may one
    /// act on them (X204).
    pub(crate) fn is_seen(self) -> bool {
        self >= Self::Present
    }

    /// Roles of someone whose whole `standing` is this one, as the reader learns
    /// them: only the one shown with their name, without what protects them,
    /// unless the reader knows them.
    pub(crate) fn standing(self, standing: &Standing) -> Option<Standing> {
        match self {
            Self::Stranger => None,
            Self::Named | Self::Present => {
                let shown = standing.roles.as_slice().first().copied();
                Some(Standing {
                    roles: HeldRoles::new(shown.into_iter().collect()).ok()?,
                    protections: Protections::new(Vec::new()).ok()?,
                })
            }
            Self::Known => Some(standing.clone()),
        }
    }

    /// Does the reader know their card, their roles and their status?
    pub(crate) fn is_known(self) -> bool {
        self == Self::Known
    }
}

/// How a reader comes across someone, whatever the rights of both.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Met {
    /// In a voice channel that the reader sees.
    pub(crate) in_voice: bool,
    /// By a message that the reader can read, or in one of their
    /// conversations.
    pub(crate) read: bool,
}

impl Met {
    /// Nowhere.
    pub(crate) const NOWHERE: Self = Self {
        in_voice: false,
        read: false,
    };
    /// By one of their messages.
    pub(crate) const READ: Self = Self {
        in_voice: false,
        read: true,
    };

    /// In a voice channel that the reader sees, or not.
    pub(crate) fn in_voice(seen: bool) -> Self {
        Self {
            in_voice: seen,
            read: false,
        }
    }
}

/// What `reader` learns of `target`, each with what they may do
/// ([`Powers::NONE`] for an unknown identity).
pub(crate) fn acquaintance(
    (reader, powers): (UserId, Powers),
    (target, rank): (UserId, Powers),
    met: Met,
) -> Acquaintance {
    if reader == target || sees_everybody(powers) || is_staff(rank) {
        Acquaintance::Known
    } else if met.in_voice {
        Acquaintance::Present
    } else if met.read {
        Acquaintance::Named
    } else {
        Acquaintance::Stranger
    }
}

/// Does someone with these powers see every member?
pub(crate) fn sees_everybody(powers: Powers) -> bool {
    powers.has(ServerRight::SeeMembers)
}

/// Is someone with these powers shown to everyone: an admin, or whoever
/// moderates the messages or the voice, or manages the members?
pub(crate) fn is_staff(powers: Powers) -> bool {
    const STAFF: [ServerRight; 3] = [
        ServerRight::ModerateMessages,
        ServerRight::ModerateVoice,
        ServerRight::ManageMembers,
    ];
    powers.is_admin() || STAFF.into_iter().any(|right| powers.has(right))
}

/// The people in the voice channels that a reader sees, as the registry last
/// knew them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Company(HashSet<UserId>);

impl Company {
    /// These people.
    pub(crate) fn of(people: impl IntoIterator<Item = UserId>) -> Self {
        Self(people.into_iter().collect())
    }

    /// How the reader meets this person, apart from what they read.
    pub(crate) fn meets(&self, user: UserId) -> Met {
        Met::in_voice(self.0.contains(&user))
    }
}

/// Where someone can be read.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Traces {
    /// Their last message in each place: whoever reads any of the place reads
    /// that one.
    pub(crate) messages: Vec<(ChannelId, MessageId)>,
    /// Who has them in a conversation, or reads them there.
    pub(crate) correspondents: BTreeSet<UserId>,
}

impl Traces {
    /// Does this reader read them? `policy` says how the reader reaches a
    /// channel; `None` for what is not a channel.
    pub(crate) fn are_read_by(
        &self,
        (reader, viewer): (UserId, Viewer),
        policy: impl Fn(ChannelId) -> Option<ChannelPolicy>,
    ) -> bool {
        self.correspondents.contains(&reader)
            || self.messages.iter().any(|(channel, last)| {
                policy(*channel).is_some_and(|policy| can_read_message(viewer, policy, *last))
            })
    }
}

#[cfg(test)]
mod tests;
