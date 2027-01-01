//! The layout as each user sees it (F74, F110, F604): the channels hidden from
//! them are left out, and the categories where they see nothing; what applies to
//! the others, what they may do there, and never a list of roles.

use std::collections::HashSet;

use disvoice_protocol::{
    CategoryInfo, ChannelAction, ChannelActions, ChannelId, ChannelInfo, ChannelKind, ChannelType,
    OwnSettings,
};

use super::{ChannelRules, Channels, Viewer, can_see_channel, can_see_voice, decide};
use crate::channel_settings;
use crate::server_info::{Layout, StoredCategory, StoredChannel};

/// The categories and the channels that a session is told.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct VisibleLayout {
    /// Categories by position.
    pub(crate) categories: Vec<CategoryInfo>,
    /// Channels by category (outside any category first) then position.
    pub(crate) channels: Vec<ChannelInfo>,
}

/// The part of the layout that `viewer` sees: the channels whose list names
/// them, and the one where they are invited (F110); the categories that hold
/// one of these, and, empty, those whose channels they would see (X211).
pub(crate) fn seen_layout(viewer: Viewer, channels: &Channels) -> Layout {
    let layout = channels.layout();
    let seen: Vec<StoredChannel> = channels
        .iter()
        .filter(|(channel, rules)| can_see_voice(viewer, channel.id, &rules.policy))
        .map(|(channel, _)| channel.clone())
        .collect();
    let holding = |channels: &[StoredChannel]| -> HashSet<_> {
        channels.iter().filter_map(|c| c.category_id).collect()
    };
    let (holding_any, holding_seen) = (holding(&layout.channels), holding(&seen));
    let would_see = |category: &StoredCategory| {
        let view = channels.view_in(category.id);
        view.is_some_and(|view| decide(viewer.powers, view).is_allowed())
    };
    let categories = layout.categories.iter().filter(|category| {
        if holding_any.contains(&category.id) {
            holding_seen.contains(&category.id)
        } else {
            would_see(category)
        }
    });
    Layout {
        defaults: layout.defaults.clone(),
        categories: categories.cloned().collect(),
        channels: seen,
    }
}

/// What `viewer` is told of the layout.
pub(crate) fn visible_layout(viewer: Viewer, channels: &Channels) -> VisibleLayout {
    let seen = seen_layout(viewer, channels);
    let admin = viewer.powers.is_admin();
    let count = |own: &channel_settings::OwnSettings| {
        // Never more than there are settings, which the type admits.
        admin
            .then(|| OwnSettings::new(own.count() as u64).ok())
            .flatten()
    };
    let categories = seen.categories.iter().map(|category| CategoryInfo {
        id: category.id,
        name: category.name.clone(),
        position: category.position,
        own_settings: count(&category.own),
    });
    let told = seen.channels.iter().filter_map(|channel| {
        let rules = channels.rules(channel.id)?;
        Some(ChannelInfo {
            id: channel.id,
            category_id: channel.category_id,
            name: channel.name.clone(),
            kind: match channel.channel_type {
                ChannelType::Voice => ChannelKind::Voice {
                    bitrate: rules.bitrate,
                },
                ChannelType::Text => ChannelKind::Text,
            },
            position: channel.position,
            history: rules.policy.history,
            formatting: rules.formatting,
            keep_files: rules.keep_files,
            keep_messages: rules.keep_messages,
            can: actions_of(viewer, channel.id, rules),
            own_settings: count(&channel.own),
        })
    });
    VisibleLayout {
        categories: categories.collect(),
        channels: told.collect(),
    }
}

/// What `viewer` may do in this channel (F604). Invited to a voice that they do
/// not see, they speak there, and share, send a webcam, launch and control as
/// their roles say; they have nothing of its chat (X198).
pub(crate) fn actions_of(viewer: Viewer, id: ChannelId, rules: &ChannelRules) -> ChannelActions {
    let listed = |action| decide(viewer.powers, rules.policy.action(action)).is_allowed();
    let sees = can_see_channel(viewer.powers, &rules.policy);
    let invited = !sees && viewer.guest == Some(id);
    let may = |action: &ChannelAction| match action {
        ChannelAction::View
        | ChannelAction::Write
        | ChannelAction::React
        | ChannelAction::SendFiles
        | ChannelAction::MentionEveryone => sees && listed(*action),
        ChannelAction::Speak => invited || (sees && listed(*action)),
        ChannelAction::Share
        | ChannelAction::Webcam
        | ChannelAction::Launch
        | ChannelAction::Control => (sees || invited) && listed(*action),
    };
    let existing = ChannelAction::ALL.into_iter();
    let existing = existing.filter(|action| action.exists_in(rules.channel_type));
    existing.filter(may).collect()
}

#[cfg(test)]
mod tests;
