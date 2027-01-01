//! What one agrees to before a change (F596, F609, F614): the channels that
//! more roles would see, those kept for less time, and those that a deleted
//! role closes. Found out in the transaction that writes the change, by the one
//! mechanism of every such request: refused with what it would do, it goes
//! through once it carries the identifier of exactly that. Whatever changed in
//! between gives another identifier, and asks again.
//!
//! The configuration file asks nothing: it has its plan (X212).

use disvoice_protocol::{
    BoundedList, CleanupCount, ErrorCode, Impact, ImpactId, ImpactKind, KeepChange, KeepChanges,
    Kept, MAX_IMPACT_CHANNELS, MemberCount, Retention, RoleId, RoleIds, ValidationError,
    ViewChange, ViewChanges,
};
use sha2::{Digest, Sha256};

use crate::cleanup::{self, is_shorter, retention_days};
use crate::net::{Context, internal};
use crate::rights::{self, ChannelRules};
use crate::storage::StoreError;
use crate::view::Access;

/// What a change does that one agrees to first, every channel of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Consequences {
    /// To the channels.
    Channels {
        /// Shown to more roles.
        opened: Vec<ViewChange>,
        /// Kept for less time.
        shortened: Vec<KeepChange>,
    },
    /// A role is deleted.
    RoleDeleted {
        /// Role.
        role_id: RoleId,
        /// How many have it.
        holders: usize,
        /// Channels that some member sees no more.
        closed: Vec<ViewChange>,
    },
}

/// A change not written for want of an agreement.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("change to agree to first")]
pub(crate) struct Unconfirmed(Box<Consequences>);

fn out_of_bounds(error: ValidationError) -> StoreError {
    StoreError::Corrupt(error.to_string())
}

/// Channels that more roles see after a change that leaves the roles in their
/// order.
pub(crate) fn opened_by(before: &Access, after: &Access) -> Result<Vec<ViewChange>, StoreError> {
    rights::opened(before.sight(), after.sight()).map_err(out_of_bounds)
}

/// Channels whose files or messages are kept for less time after a change,
/// whatever shortens it (F614). One that keeps a value of its own is not there.
pub(crate) fn shortened_by(before: &Access, after: &Access) -> Vec<KeepChange> {
    let kept = |rules: &ChannelRules| Kept {
        keep_files: rules.keep_files,
        keep_messages: rules.keep_messages,
    };
    let changes = after.channels.iter().filter_map(|(channel, now)| {
        Some(KeepChange {
            channel_id: channel.id,
            before: kept(before.channels.rules(channel.id)?),
            after: kept(now),
        })
    });
    let shorter = |KeepChange { before, after, .. }: &KeepChange| {
        is_shorter(after.keep_files, before.keep_files)
            || is_shorter(after.keep_messages, before.keep_messages)
    };
    changes.filter(shorter).collect()
}

/// What deleting this role does.
pub(crate) fn deletion_of(
    role_id: RoleId,
    before: &Access,
    after: &Access,
) -> Result<Consequences, StoreError> {
    let closed = rights::closed(before.sight(), after.sight());
    Ok(Consequences::RoleDeleted {
        role_id,
        holders: before.roles.holders_of(role_id),
        closed: closed.map_err(out_of_bounds)?,
    })
}

impl Consequences {
    /// Nothing to agree to, or agreed to exactly this?
    pub(crate) fn agreed(self, confirmed: Option<ImpactId>) -> Result<(), Unconfirmed> {
        let nothing = match &self {
            Self::Channels { opened, shortened } => opened.is_empty() && shortened.is_empty(),
            Self::RoleDeleted { closed, .. } => closed.is_empty(),
        };
        if nothing || confirmed == Some(self.id()) {
            Ok(())
        } else {
            Err(Unconfirmed(Box::new(self)))
        }
    }

    /// Identifier of these consequences: every channel, listed to the admin or
    /// not, whatever the order of the channels and of the roles. What would
    /// leave is not in it: it ages at every second.
    fn id(&self) -> ImpactId {
        let mut print = Print(Sha256::new());
        match self {
            Self::Channels { opened, shortened } => {
                print.number(0);
                print.views(opened);
                print.durations(shortened);
            }
            Self::RoleDeleted {
                role_id,
                holders,
                closed,
            } => {
                print.number(1);
                print.number(role_id.get());
                print.number(*holders as u64);
                print.views(closed);
            }
        }
        ImpactId::from_bytes(print.0.finalize().into())
    }

    /// What is told of it: the first channels, and how many there are.
    fn impact(&self, leaving: CleanupCount) -> Result<Impact, ValidationError> {
        let views = |changes: &[ViewChange]| {
            let listed = changes.iter().take(MAX_IMPACT_CHANNELS).cloned();
            Ok::<_, ValidationError>(ViewChanges {
                channels: BoundedList::new(listed.collect())?,
                total: total(changes),
            })
        };
        let kind = match self {
            Self::Channels { opened, shortened } => {
                let listed = shortened.iter().take(MAX_IMPACT_CHANNELS).copied();
                ImpactKind::Channels {
                    opened: views(opened)?,
                    shortened: KeepChanges {
                        channels: BoundedList::new(listed.collect())?,
                        total: total(shortened),
                    },
                    leaving,
                }
            }
            Self::RoleDeleted {
                role_id,
                holders,
                closed,
            } => ImpactKind::RoleDeleted {
                role_id: *role_id,
                holders: MemberCount::new(*holders as u64)?,
                closed: views(closed)?,
            },
        };
        let id = self.id();
        Ok(Impact { id, kind })
    }
}

fn total<T>(changes: &[T]) -> u32 {
    u32::try_from(changes.len()).unwrap_or(u32::MAX)
}

impl Unconfirmed {
    /// The refusal, with what would leave the channels now: counted after the
    /// transaction, which a long history would hold.
    pub(crate) async fn refusal(self, context: &Context) -> ErrorCode {
        let leaving = match self.0.as_ref() {
            Consequences::Channels { shortened, .. } => cleanup::leaving(context, shortened).await,
            Consequences::RoleDeleted { .. } => Ok(CleanupCount::default()),
        };
        match leaving {
            Ok(leaving) => self.told(leaving),
            Err(error) => error,
        }
    }

    fn told(&self, leaving: CleanupCount) -> ErrorCode {
        match self.0.impact(leaving) {
            Ok(impact) => ErrorCode::ConfirmationRequired {
                impact: Box::new(impact),
            },
            Err(error) => internal(error),
        }
    }
}

impl From<Unconfirmed> for ErrorCode {
    /// Without counting what would leave; see [`Unconfirmed::refusal`].
    fn from(unconfirmed: Unconfirmed) -> Self {
        unconfirmed.told(CleanupCount::default())
    }
}

/// What an identifier is made of: each list after its length, so that two
/// different changes never write the same bytes.
struct Print(Sha256);

impl Print {
    fn number(&mut self, number: u64) {
        self.0.update(number.to_le_bytes());
    }

    fn views(&mut self, changes: &[ViewChange]) {
        let mut changes: Vec<&ViewChange> = changes.iter().collect();
        changes.sort_by_key(|change| change.channel_id);
        self.number(changes.len() as u64);
        for change in changes {
            self.number(change.channel_id.get());
            self.roles(&change.before);
            self.roles(&change.after);
        }
    }

    fn roles(&mut self, roles: &RoleIds) {
        let roles = roles.clone().sorted();
        self.number(roles.as_slice().len() as u64);
        for role in roles.as_slice() {
            self.number(role.get());
        }
    }

    fn durations(&mut self, changes: &[KeepChange]) {
        let mut changes = changes.to_vec();
        changes.sort_by_key(|change| change.channel_id);
        self.number(changes.len() as u64);
        for change in changes {
            self.number(change.channel_id.get());
            for kept in [change.before, change.after] {
                self.duration(kept.keep_files);
                self.duration(kept.keep_messages);
            }
        }
    }

    fn duration(&mut self, kept: Retention) {
        // 0 for what is kept forever.
        self.number(retention_days(kept).unwrap_or_default().unsigned_abs());
    }
}

#[cfg(test)]
mod tests;
