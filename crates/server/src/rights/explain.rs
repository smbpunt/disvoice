//! « See as » (F610): what someone may do in a channel, and why. Only the words
//! of a decision are found here; the decision is the one that requests meet.

use disvoice_protocol::{
    AccessAnswer, AccessGrant, AccessLack, ChannelAction, ChannelId, ExplainedAction,
    ExplainedActions, RoleKind, SettingsScope, ValidationError,
};

use super::layout::{decide_there, existing_in};
use super::playback::while_switched;
use super::{ChannelRules, Decision, Roles, StoredRights, Viewer, Why, WhyNot};
use crate::channel_settings::Level;
use crate::server_info::StoredChannel;

/// Why nothing is explained.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub(crate) enum NotExplained {
    /// No such channel.
    #[error("no such channel")]
    NotFound,
    /// A decision that the lists of a channel never give.
    #[error("unexpected decision in a channel: {0:?}")]
    Unexpected(Decision),
    /// Something stored is out of the bounds of the protocol.
    #[error(transparent)]
    OutOfBounds(#[from] ValidationError),
}

/// What `viewer` may do in this channel, action by action, with the rights of
/// `stored`, which theirs come from.
pub(crate) fn explain(
    stored: &StoredRights,
    viewer: Viewer,
    id: ChannelId,
) -> Result<ExplainedActions, NotExplained> {
    let mut channels = stored.channels.iter();
    let found = channels.find(|(channel, _)| channel.id == id);
    let (channel, rules) = found.ok_or(NotExplained::NotFound)?;
    let explained = existing_in(rules).map(|action| {
        let decision = decide_there(viewer, id, rules, action);
        // Hidden first: what plays in a channel that one does not see is not
        // what is missing.
        let played = matches!(action, ChannelAction::Launch | ChannelAction::Control);
        let decision = if played && !is_hidden(action, decision) {
            while_switched(stored.playback, decision)
        } else {
            decision
        };
        let answer = told(action, decision, &stored.roles, (channel, rules))?;
        Ok(ExplainedAction { action, answer })
    });
    let explained: Result<Vec<_>, NotExplained> = explained.collect();
    Ok(ExplainedActions::new(explained?)?)
}

/// Is it seeing the channel that is missing, for another action?
fn is_hidden(asked: ChannelAction, decision: Decision) -> bool {
    matches!(decision, Decision::Denied(WhyNot::NotListed { action, .. }) if action != asked)
}

/// A decision about `asked`, in the words of the protocol.
fn told(
    asked: ChannelAction,
    decision: Decision,
    roles: &Roles,
    (channel, rules): (&StoredChannel, &ChannelRules),
) -> Result<AccessAnswer, NotExplained> {
    let unexpected = || NotExplained::Unexpected(decision);
    let answer = match decision {
        Decision::Allowed(Why::Listed { rank, level }) => {
            let role = roles.ranked(rank).ok_or_else(unexpected)?;
            AccessAnswer::Yes(match role.kind {
                RoleKind::Admin => AccessGrant::Admin,
                RoleKind::Custom | RoleKind::Visitor | RoleKind::Everyone => AccessGrant::Role {
                    role_id: role.id,
                    from: scope(level, channel),
                },
            })
        }
        Decision::Allowed(Why::Moved) => AccessAnswer::Yes(AccessGrant::Moved),
        Decision::Denied(WhyNot::NotListed { action, level }) => {
            let roles = roles.ids_in(*rules.named.get(action))?;
            let from = scope(level, channel);
            AccessAnswer::No(if is_hidden(asked, decision) {
                AccessLack::Hidden { roles, from }
            } else {
                AccessLack::Roles { roles, from }
            })
        }
        Decision::Denied(WhyNot::SwitchedOff) => AccessAnswer::No(AccessLack::SwitchedOff),
        Decision::Allowed(_) | Decision::Denied(_) => return Err(unexpected()),
    };
    Ok(answer)
}

/// Where a list that applies to this channel is set.
fn scope(level: Level, channel: &StoredChannel) -> SettingsScope {
    match (level, channel.category_id) {
        (Level::Channel, _) => SettingsScope::Channel {
            channel_id: channel.id,
        },
        (Level::Category, Some(category_id)) => SettingsScope::Category { category_id },
        (Level::Category, None) | (Level::Server, _) => SettingsScope::Server,
    }
}

#[cfg(test)]
mod tests;
