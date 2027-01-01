//! Channels of the tests, with the roles of [`fixtures`]: what applies to them
//! on a server open to everyone.

use disvoice_protocol::{ChannelType, HistoryMode};

use super::{ChannelPolicy, ChannelRules, Channels};
use crate::channel_settings::OwnSettings;
use crate::channel_settings::fixtures::{channel, open_layout, reserved};
use crate::rights::fixtures::roles_of;
use crate::server_info::{Layout, StoredChannel};

/// What these channels give, on a server open to everyone.
pub(crate) fn open_channels(channels: Vec<StoredChannel>) -> Channels {
    channels_of(open_layout(channels))
}

/// What this layout gives.
pub(crate) fn channels_of(layout: Layout) -> Channels {
    Channels::new(layout, &roles_of(&[]))
}

/// What applies to a channel with these settings of its own.
pub(crate) fn rules_with(channel_type: ChannelType, own: OwnSettings) -> ChannelRules {
    let channels = open_channels(vec![channel(1, channel_type, own)]);
    let (_, rules) = channels.iter().next().unwrap();
    rules.clone()
}

/// Who sees a text channel with these settings of its own, and does what there.
pub(crate) fn policy_with(own: OwnSettings) -> ChannelPolicy {
    rules_with(ChannelType::Text, own).policy
}

/// Text channel open to everyone, with this history.
pub(crate) fn open_policy(history: HistoryMode) -> ChannelPolicy {
    with_history(OwnSettings::default(), history)
}

/// Text channel reserved to the admins, with this history.
pub(crate) fn reserved_policy(history: HistoryMode) -> ChannelPolicy {
    with_history(reserved(), history)
}

fn with_history(own: OwnSettings, history: HistoryMode) -> ChannelPolicy {
    let mut policy = policy_with(own);
    policy.history = history;
    policy
}
