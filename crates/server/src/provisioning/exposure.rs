//! What a plan shows to more roles (F618, X212): nobody is asked about it, so
//! the plan says it, one line for each channel. The roles and the channels are
//! those that the plan would write, judged by `rights` as they would be.

use std::sync::Arc;

use disvoice_protocol::{
    CategoryId, ChangeAction, ChangeSummary, ConfigChange, Id, MAX_IMPACT_CHANNELS, Position,
    RoleId, RoleKind, RoleName, ViewChange,
};

use super::apply::target::{Target, roles};
use super::apply::{ApplyError, Created};
use super::state::role_entries;
use super::{ConfigStateStore, ProvisioningError};
use crate::agreement::opened_by;
use crate::config::{ChannelEntry, ConfigDocument, exposure_text, more_exposures_text, recognized};
use crate::rights::{Channels, Roles};
use crate::view::Access;

/// A line for each channel that the plan from the state to `target` shows to
/// more roles, in the order of the server; beyond fifty, how many others.
pub(super) fn exposures<S: ConfigStateStore>(
    store: &S,
    target: &ConfigDocument,
) -> Result<Vec<ConfigChange>, ProvisioningError> {
    let before = Access::now(store)?;
    let after = planned(&before, target)?;
    let opened = opened_by(&before, &after)?;
    let listed = opened.iter().take(MAX_IMPACT_CHANNELS);
    let mut lines: Vec<String> = listed
        .filter_map(|change| line(change, target, (&before.roles, &after.roles)))
        .collect();
    match opened.len().saturating_sub(MAX_IMPACT_CHANNELS) {
        0 => {}
        more => lines.push(more_exposures_text(more)),
    }
    let changes = lines.into_iter().map(|line| {
        Ok(ConfigChange {
            action: ChangeAction::Expose,
            summary: ChangeSummary::new(line)?,
        })
    });
    changes.collect()
}

/// What is said of a channel.
fn line(
    change: &ViewChange,
    target: &ConfigDocument,
    (before, after): (&Roles, &Roles),
) -> Option<String> {
    let channel = target.channel(change.channel_id)?;
    let (seen_by, shown_to) = (change.before.as_slice(), change.after.as_slice());
    // Those who did not see it first: a long list is cut at its end.
    let (known, new): (Vec<RoleId>, Vec<RoleId>) =
        shown_to.iter().partition(|role| seen_by.contains(role));
    Some(exposure_text(
        &channel.name,
        &names(before, seen_by),
        &names(after, &[new, known].concat()),
    ))
}

/// Names of these roles; that of everybody alone, if it is one of them.
fn names(roles: &Roles, ids: &[RoleId]) -> Vec<RoleName> {
    let listed = || ids.iter().filter_map(|id| roles.role(*id));
    let everybody = listed().find(|role| role.kind == RoleKind::Everyone);
    match everybody {
        Some(role) => vec![role.name.clone()],
        None => listed().map(|role| role.name.clone()).collect(),
    }
}

/// The rights once `target` is applied. Who has the roles does not count: a role
/// that nobody has sees its channels too.
fn planned(before: &Access, target: &ConfigDocument) -> Result<Access, ProvisioningError> {
    let current = role_entries(&before.roles)?;
    let known = recognized(&current, target.roles());
    let mut created = Created::default();
    let used = before.roles.list().iter().map(|role| role.id.get());
    let mut next = Unused::after(used);
    for (position, known) in positions().zip(known) {
        if known.is_none() {
            created.roles.insert(position, next.id()?);
        }
    }
    let layout = before.channels.layout();
    let used = layout.categories.iter().map(|category| category.id.get());
    let mut next = Unused::after(used);
    let used = layout.channels.iter().map(|channel| channel.id.get());
    let mut next_channel = Unused::after(used);
    let mut place = |category, channels: &[ChannelEntry]| -> Result<(), ApplyError> {
        for (position, channel) in positions().zip(channels) {
            if channel.id.is_none() {
                let id = next_channel.id()?;
                created.channels.insert((category, position), id);
            }
        }
        Ok(())
    };
    place(None, target.channels())?;
    for (position, category) in positions().zip(target.categories()) {
        let id: CategoryId = match category.id {
            Some(id) => id,
            None => *created.categories.entry(position).or_insert(next.id()?),
        };
        place(Some(id), &category.channels)?;
    }
    let roles = roles((&current, target), &created)?;
    let layout = Target {
        roles: &roles,
        created: &created,
    }
    .layout(target)?;
    let roles = Roles::new(roles, []);
    Ok(Access {
        channels: Arc::new(Channels::new(layout, &roles)),
        roles: Arc::new(roles),
    })
}

fn positions() -> impl Iterator<Item = Position> {
    (0..).map(Position)
}

/// Identifiers that nothing has, for what is not created yet.
struct Unused(u64);

impl Unused {
    fn after(used: impl Iterator<Item = u64>) -> Self {
        Self(used.max().unwrap_or(0))
    }

    fn id<M>(&mut self) -> Result<Id<M>, ApplyError> {
        self.0 += 1;
        Id::new(self.0).map_err(|_| ApplyError::MissingId)
    }
}
