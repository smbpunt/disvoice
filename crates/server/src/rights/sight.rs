//! Who sees each channel before and after a change, for the agreement that it
//! asks for: the channels that it opens (F609), and those that a deleted role
//! closes to some member (F596).

use disvoice_protocol::{ChannelAction, ChannelId, RoleId, RoleIds, ValidationError, ViewChange};

use super::{Channels, Roles, can_see_channel};

/// The roles and the channels at one instant.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Sight<'a> {
    /// Roles, and who has them.
    pub(crate) roles: &'a Roles,
    /// Channels and what applies to them.
    pub(crate) channels: &'a Channels,
}

impl Sight<'_> {
    /// The roles that see this channel, from the highest, without that of the
    /// admins; none for a channel that is not there.
    fn viewers(self, id: ChannelId) -> Result<RoleIds, ValidationError> {
        let policy = self.channels.policy(id).unwrap_or_default();
        let list = policy.allowed.get(ChannelAction::View);
        self.roles.ids_in(list.roles)
    }
}

fn change(
    channel_id: ChannelId,
    (before, after): (Sight<'_>, Sight<'_>),
) -> Result<ViewChange, ValidationError> {
    Ok(ViewChange {
        channel_id,
        before: before.viewers(channel_id)?,
        after: after.viewers(channel_id)?,
    })
}

/// Channels of both that some role, held or not, sees `after` and not `before`,
/// in the order of the server (F609, F618, X212). A role created in between saw
/// what its parent did: it only gives more if a list quotes it.
pub(crate) fn opened(
    before: Sight<'_>,
    after: Sight<'_>,
) -> Result<Vec<ViewChange>, ValidationError> {
    let ids = after.channels.iter().map(|(channel, _)| channel.id);
    let known = ids.filter(|id| before.channels.policy(*id).is_some());
    let changes: Result<Vec<_>, _> = known.map(|id| change(id, (before, after))).collect();
    let opens = |change: &ViewChange| {
        let mut viewers = change.after.as_slice().iter();
        let saw = |role| {
            let role = known_as(role, (before.roles, after.roles));
            role.is_some_and(|role| change.before.as_slice().contains(&role))
        };
        !viewers.all(|role| saw(*role))
    };
    Ok(changes?.into_iter().filter(opens).collect())
}

/// This role, or the nearest one whose rights it has that there was `before`.
fn known_as(role: RoleId, (before, after): (&Roles, &Roles)) -> Option<RoleId> {
    let mut current = Some(role);
    // Each parent once: a loop, which the writes refuse, would not hold it.
    for _ in 0..=after.list().len() {
        let id = current?;
        if before.role(id).is_some() {
            return Some(id);
        }
        current = after.role(id)?.parent;
    }
    None
}

/// Channels that some known identity sees `before` and no more `after`, in the
/// order of the server (F596).
pub(crate) fn closed(
    before: Sight<'_>,
    after: Sight<'_>,
) -> Result<Vec<ViewChange>, ValidationError> {
    let users = before.roles.kinds_of_holders(after.roles);
    let powers = users.into_iter().filter_map(|user| {
        let powers = (before.roles.powers_of(user), after.roles.powers_of(user));
        powers.0.zip(powers.1)
    });
    let powers: Vec<_> = powers.collect();
    let is_closed = |id| {
        let policies = before.channels.policy(id).zip(after.channels.policy(id));
        policies.is_some_and(|(then, now)| {
            powers
                .iter()
                .any(|(old, new)| can_see_channel(*old, &then) && !can_see_channel(*new, &now))
        })
    };
    let channels = before.channels.iter().map(|(channel, _)| channel.id);
    channels
        .filter(|id| is_closed(*id))
        .map(|id| change(id, (before, after)))
        .collect()
}
