//! Who sees each channel before and after a change, for the agreement that it
//! asks for: the channels that it opens (F609), and those that a deleted role
//! closes to some member (F596).

use disvoice_protocol::{ChannelAction, ChannelId, RoleIds, ValidationError, ViewChange};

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

/// Channels that some role, held or not, sees `after` and not `before`, in the
/// order of the server (F609, X212). The roles of both are in the same order,
/// as a change of the channels or of a parent leaves them.
pub(crate) fn opened(
    before: Sight<'_>,
    after: Sight<'_>,
) -> Result<Vec<ViewChange>, ValidationError> {
    let opened = after.channels.opened_since(before.channels);
    opened
        .map(|channel| change(channel.id, (before, after)))
        .collect()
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
