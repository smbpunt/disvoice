//! The database state seen as a configuration document (F87): the same
//! description as the file, to plan and for the revision.

use std::collections::HashMap;

use disvoice_protocol::{ChannelId, ChannelInfo, CleanupCount, CleanupTarget, Timestamp};

use crate::cleanup::CleanupReader;
use crate::config::{
    BanEntry, CategoryEntry, ChannelEntry, ChannelSettings, ConfigDocument, DocumentParts,
    MessageCounts, NetworkConfig, ServerSettings, all_channels,
};
use crate::link_preview::settings::PreviewSettingsReader;
use crate::moderation::{AdminKeys, BanList};
use crate::server_info::{Layout, LayoutStore, SettingsStore};
use crate::storage::StoreError;

/// Reading of the whole configurable state, and of the number of messages of each
/// channel and of what a retention removes, for the plan text (« supprime
/// #général et ses 340 messages »). Admins and bans are rendered in a
/// stable order: the revision depends on it.
pub(crate) trait ConfigStateStore:
    SettingsStore + LayoutStore + AdminKeys + BanList + CleanupReader + PreviewSettingsReader
{
    /// Number of messages of each channel that has at least one.
    fn message_counts(&self) -> Result<Vec<(ChannelId, u64)>, StoreError>;
}

/// Document describing the database state; `network` is the one the
/// server uses (the protocol does not change it).
pub(crate) fn read_state<S: ConfigStateStore>(
    store: &S,
    network: &NetworkConfig,
) -> Result<ConfigDocument, StoreError> {
    let stored = store.server_settings()?;
    let (channels, categories) = layout_entries(&store.layout()?);
    let bans = store
        .bans()?
        .into_iter()
        .map(|ban| BanEntry {
            public_key: ban.public_key,
            expiry: ban.expiry,
        })
        .collect();
    let parts = DocumentParts {
        settings: ServerSettings {
            name: stored.name,
            max_users: stored.max_users,
            default_bitrate: stored.default_bitrate,
            video: stored.video,
            priority_attenuation: stored.priority_attenuation,
            storage: stored.limits,
            gif_library: stored.gif_library,
            profile: stored.profile_features,
            direct: stored.direct,
            direct_keep: stored.direct_keep,
            server_photo: stored.server_photo,
            link_previews: stored.link_previews,
            playback: stored.playback,
        },
        network: network.clone(),
        preview_domains: store.preview_settings()?.domains().clone(),
        admins: store.admin_keys()?,
        bans,
        channels,
        categories,
    };
    ConfigDocument::new(parts).map_err(|error| StoreError::Corrupt(error.to_string()))
}

/// Channels outside any category, then categories and their channels, in the
/// display order of the layout.
fn layout_entries(layout: &Layout) -> (Vec<ChannelEntry>, Vec<CategoryEntry>) {
    let channels_of = |category| {
        layout
            .channels
            .iter()
            .filter(move |channel| channel.category_id == category)
            .map(channel_entry)
            .collect()
    };
    let categories = layout
        .categories
        .iter()
        .map(|category| CategoryEntry {
            id: Some(category.id),
            name: category.name.clone(),
            channels: channels_of(Some(category.id)),
        })
        .collect();
    (channels_of(None), categories)
}

fn channel_entry(channel: &ChannelInfo) -> ChannelEntry {
    ChannelEntry {
        id: Some(channel.id),
        name: channel.name.clone(),
        settings: ChannelSettings {
            kind: channel.kind,
            history: channel.history,
            audience: channel.audience,
            formatting: channel.formatting,
            files: channel.files,
            keep_files: channel.keep_files,
            keep_messages: channel.keep_messages,
        },
    }
}

/// Number of messages per channel, and what each retention changed by the
/// target removes at once, that of the direct messages included (F368),
/// read once from the database.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ChannelCounts {
    messages: HashMap<ChannelId, u64>,
    cuts: HashMap<ChannelId, CleanupCount>,
    direct: CleanupCount,
}

impl ChannelCounts {
    /// Database counts, for the plan from `current` to `target` at `now`.
    pub(crate) fn read<S: ConfigStateStore>(
        store: &S,
        (current, target): (&ConfigDocument, &ConfigDocument),
        now: Timestamp,
    ) -> Result<Self, StoreError> {
        let mut cuts = HashMap::new();
        for (id, kept) in retention_changes(current, target) {
            let (keep_files, keep_messages) = kept;
            let retention = CleanupTarget::Retention {
                channel_id: id,
                keep_files,
                keep_messages,
            };
            cuts.insert(id, crate::cleanup::preview(store, retention, now)?.count);
        }
        let messages = store.message_counts()?.into_iter().collect();
        let (before, after) = (current.settings(), target.settings());
        let direct = match crate::cleanup::direct_retention(after.direct_keep) {
            Some(purge) if before.direct_keep != after.direct_keep => {
                crate::cleanup::preview(store, purge, now)?.count
            }
            Some(_) | None => CleanupCount::default(),
        };
        Ok(Self {
            messages,
            cuts,
            direct,
        })
    }
}

/// Channels whose retention `target` changes, with the new one.
fn retention_changes(
    current: &ConfigDocument,
    target: &ConfigDocument,
) -> Vec<(
    ChannelId,
    (disvoice_protocol::Retention, disvoice_protocol::Retention),
)> {
    let kept = |channel: &ChannelEntry| {
        let settings = channel.settings;
        (settings.keep_files, settings.keep_messages)
    };
    let before: HashMap<ChannelId, _> = all_channels(current.channels(), current.categories())
        .filter_map(|channel| Some((channel.id?, kept(channel))))
        .collect();
    all_channels(target.channels(), target.categories())
        .filter_map(|channel| Some((channel.id?, kept(channel))))
        .filter(|(id, after)| before.get(id).is_some_and(|old| old != after))
        .collect()
}

impl MessageCounts for ChannelCounts {
    fn message_count(&self, channel: ChannelId) -> u64 {
        self.messages.get(&channel).copied().unwrap_or(0)
    }

    fn retention_cut(&self, channel: ChannelId) -> CleanupCount {
        self.cuts.get(&channel).copied().unwrap_or_default()
    }

    fn direct_cut(&self) -> CleanupCount {
        self.direct
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use disvoice_protocol::{
        CategoryId, CategoryInfo, CategoryName, ChannelAudience, ChannelKind, ChannelName,
        HistoryMode, Position,
    };

    fn info(id: u64, category: Option<u64>, position: u32) -> ChannelInfo {
        ChannelInfo {
            id: ChannelId::new(id).unwrap(),
            category_id: category.map(|id| CategoryId::new(id).unwrap()),
            name: ChannelName::new(format!("c{id}")).unwrap(),
            kind: ChannelKind::Text,
            position: Position(position),
            history: HistoryMode::Full,
            audience: ChannelAudience::Admins,
            formatting: disvoice_protocol::ChannelFormatting::Enabled,
            files: disvoice_protocol::FilePolicy::default(),
            keep_files: disvoice_protocol::Retention::default(),
            keep_messages: disvoice_protocol::Retention::default(),
        }
    }

    #[test]
    fn layout_becomes_entries_in_display_order() {
        let layout = Layout {
            categories: vec![CategoryInfo {
                id: CategoryId::new(7).unwrap(),
                name: CategoryName::new("Jeux").unwrap(),
                position: Position(0),
            }],
            channels: vec![info(3, None, 0), info(1, Some(7), 0), info(2, Some(7), 1)],
        };
        let (root, categories) = layout_entries(&layout);
        let ids = |entries: &[ChannelEntry]| -> Vec<u64> {
            entries
                .iter()
                .filter_map(|c| c.id.map(ChannelId::get))
                .collect()
        };
        assert_eq!(ids(&root), [3]);
        assert_eq!(categories.len(), 1);
        assert_eq!(categories[0].id, CategoryId::new(7).ok());
        assert_eq!(ids(&categories[0].channels), [1, 2]);
        assert_eq!(root[0].settings.history, HistoryMode::Full);
        assert_eq!(root[0].settings.audience, ChannelAudience::Admins);
    }

    #[test]
    fn unknown_channel_has_no_message() {
        let id = ChannelId::new(4).unwrap();
        let counts = ChannelCounts {
            messages: HashMap::from([(id, 3)]),
            cuts: HashMap::new(),
            direct: CleanupCount::default(),
        };
        assert_eq!(counts.message_count(id), 3);
        assert_eq!(counts.message_count(ChannelId::new(5).unwrap()), 0);
    }
}
