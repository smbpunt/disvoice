//! L'état de la base vu comme un document de configuration (F87) : la même
//! description que le fichier, pour planifier et pour la révision.

use std::collections::HashMap;

use disvoice_protocol::{ChannelId, ChannelInfo};

use crate::config::{
    BanEntry, CategoryEntry, ChannelEntry, ChannelSettings, ConfigDocument, DocumentParts,
    MessageCounts, NetworkConfig, ServerSettings,
};
use crate::moderation::{AdminKeys, BanList};
use crate::server_info::{Layout, LayoutStore, SettingsStore};
use crate::storage::StoreError;

/// Lecture de tout l'état configurable, et du nombre de messages de chaque
/// canal pour le texte du plan (« supprime #général et ses 340 messages »).
/// Admins et bannissements sont rendus dans un ordre stable : la révision en
/// dépend.
pub(crate) trait ConfigStateStore:
    SettingsStore + LayoutStore + AdminKeys + BanList
{
    /// Nombre de messages de chaque canal qui en a au moins un.
    fn message_counts(&self) -> Result<Vec<(ChannelId, u64)>, StoreError>;
}

/// Document qui décrit l'état de la base ; `network` est celui que le
/// serveur utilise (le protocole ne le change pas).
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
            share_max_bitrate: stored.share_max_bitrate,
        },
        network: network.clone(),
        admins: store.admin_keys()?,
        bans,
        channels,
        categories,
    };
    ConfigDocument::new(parts).map_err(|error| StoreError::Corrupt(error.to_string()))
}

/// Canaux hors catégorie, puis catégories et leurs canaux, dans l'ordre
/// d'affichage de la disposition.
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
        },
    }
}

/// Nombre de messages par canal, lu une fois en base.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ChannelCounts(HashMap<ChannelId, u64>);

impl ChannelCounts {
    /// Comptes de la base.
    pub(crate) fn read<S: ConfigStateStore>(store: &S) -> Result<Self, StoreError> {
        Ok(Self(store.message_counts()?.into_iter().collect()))
    }
}

impl MessageCounts for ChannelCounts {
    fn message_count(&self, channel: ChannelId) -> u64 {
        self.0.get(&channel).copied().unwrap_or(0)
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
        let counts = ChannelCounts(HashMap::from([(id, 3)]));
        assert_eq!(counts.message_count(id), 3);
        assert_eq!(counts.message_count(ChannelId::new(5).unwrap()), 0);
    }
}
