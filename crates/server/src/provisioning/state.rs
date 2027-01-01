//! The database state seen as a configuration document (F87): the same
//! description as the file, to plan and for the revision.

use std::collections::HashMap;

use disvoice_protocol::{
    ChannelId, CleanupCount, CleanupTarget, Retention, RoleId, RoleName, Timestamp,
};

use crate::channel_settings::RoleList;
use crate::cleanup::CleanupReader;
use crate::config::{
    BanEntry, CategoryEntry, ChannelEntry, ChannelSettings, ConfigDocument, DocumentParts,
    NetworkConfig, RoleEntry, RoleNames, RoleSettings, ServerFacts, ServerSettings,
};
use crate::link_preview::settings::PreviewSettingsReader;
use crate::moderation::{AdminKeys, BanList};
use crate::rights::{Role, Roles};
use crate::roles::RolesReader;
use crate::server_info::{Layout, LayoutStore, SettingsStore, StoredChannel};
use crate::storage::StoreError;

/// Reading of the whole configurable state, and of the number of messages of each
/// channel and of what a retention removes, for the plan text (« supprime
/// #général et ses 340 messages »). Admins and bans are rendered in a
/// stable order: the revision depends on it.
pub(crate) trait ConfigStateStore:
    SettingsStore
    + LayoutStore
    + RolesReader
    + AdminKeys
    + BanList
    + CleanupReader
    + PreviewSettingsReader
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
    let (layout, roles) = (store.layout()?, store.roles_now()?);
    let names = |list: &RoleList| names_of(&roles, list);
    let (channels, categories) = layout_entries(&layout, &names)?;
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
        roles: role_entries(&roles)?,
        defaults: layout.defaults.with_lists(names)?,
        network: network.clone(),
        preview_domains: store.preview_settings()?.domains().clone(),
        admins: store.admin_keys()?,
        bans,
        channels,
        categories,
    };
    ConfigDocument::new(parts).map_err(|error| StoreError::Corrupt(error.to_string()))
}

/// Roles, the highest first, each parent quoted by its name.
pub(super) fn role_entries(roles: &Roles) -> Result<Vec<RoleEntry>, StoreError> {
    let entry = |role: &Role| {
        let parent = role.parent.map(|parent| name_of(roles, parent));
        Ok(RoleEntry {
            id: Some(role.id),
            kind: role.kind,
            name: role.name.clone(),
            settings: RoleSettings {
                color: role.color,
                parent: parent.transpose()?,
                rights: role.rights,
            },
        })
    };
    roles.list().iter().map(entry).collect()
}

fn name_of(roles: &Roles, id: RoleId) -> Result<RoleName, StoreError> {
    let role = roles.role(id);
    let role = role.ok_or_else(|| StoreError::Corrupt(format!("role {id} unknown")))?;
    Ok(role.name.clone())
}

/// Names of the roles of a list.
fn names_of(roles: &Roles, list: &RoleList) -> Result<RoleNames, StoreError> {
    let names = list.ids().iter().map(|id| name_of(roles, *id));
    Ok(RoleNames::new(
        names.collect::<Result<Vec<_>, StoreError>>()?,
    ))
}

/// Channels outside any category, then categories and their channels, in the
/// display order of the layout.
fn layout_entries(
    layout: &Layout,
    names: &impl Fn(&RoleList) -> Result<RoleNames, StoreError>,
) -> Result<(Vec<ChannelEntry>, Vec<CategoryEntry>), StoreError> {
    let entry = |channel: &StoredChannel| {
        Ok(ChannelEntry {
            id: Some(channel.id),
            name: channel.name.clone(),
            settings: ChannelSettings {
                channel_type: channel.channel_type,
                own: channel.own.with_lists(names)?,
            },
        })
    };
    let channels_of = |category| {
        let channels = layout.channels.iter();
        let channels = channels.filter(|channel| channel.category_id == category);
        channels.map(entry).collect::<Result<Vec<_>, StoreError>>()
    };
    let categories = layout.categories.iter().map(|category| {
        Ok(CategoryEntry {
            id: Some(category.id),
            name: category.name.clone(),
            own: category.own.with_lists(names)?,
            channels: channels_of(Some(category.id))?,
        })
    });
    Ok((
        channels_of(None)?,
        categories.collect::<Result<_, StoreError>>()?,
    ))
}

/// Holders of each role, number of messages per channel, and what each retention
/// changed by the
/// target removes at once, that of the direct messages included (F368),
/// read once from the database.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct StoreFacts {
    holders: HashMap<RoleId, usize>,
    messages: HashMap<ChannelId, u64>,
    cuts: HashMap<ChannelId, CleanupCount>,
    direct: CleanupCount,
}

impl StoreFacts {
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
        let roles = store.roles_now()?;
        let held = roles.list().iter();
        let held = held.map(|role| (role.id, roles.holders_of(role.id)));
        Ok(Self {
            holders: held.collect(),
            messages,
            cuts,
            direct,
        })
    }
}

/// Channels whose retention `target` changes, whatever says so, with the new
/// one.
fn retention_changes(
    current: &ConfigDocument,
    target: &ConfigDocument,
) -> Vec<(ChannelId, (Retention, Retention))> {
    let before: HashMap<ChannelId, _> = current.retentions().collect();
    let after = target.retentions();
    let changed = after.filter(|(id, kept)| before.get(id).is_some_and(|old| old != kept));
    changed.collect()
}

impl ServerFacts for StoreFacts {
    fn role_holders(&self, role: RoleId) -> usize {
        self.holders.get(&role).copied().unwrap_or(0)
    }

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
    use crate::channel_settings::OwnSettings;
    use crate::channel_settings::fixtures::{channel, every_own, reserved, starting};
    use crate::rights::fixtures::{EVERYONE, roles_of};
    use crate::server_info::StoredCategory;
    use disvoice_protocol::{CategoryId, CategoryName, ChannelAction, ChannelType, Position};

    /// The entries keep the order and the settings; each role of a list is
    /// quoted by its name.
    #[test]
    fn layout_becomes_entries_in_display_order() {
        let category = CategoryId::new(7).ok();
        let placed = |id, category_id, own| StoredChannel {
            category_id,
            ..channel(id, ChannelType::Voice, own)
        };
        let layout = Layout {
            defaults: starting(),
            categories: vec![StoredCategory {
                id: category.unwrap(),
                name: CategoryName::new("Jeux").unwrap(),
                position: Position(0),
                own: every_own(&[EVERYONE]),
            }],
            channels: vec![
                placed(3, None, reserved()),
                placed(1, category, OwnSettings::default()),
                placed(2, category, OwnSettings::default()),
            ],
        };
        let roles = roles_of(&[]);
        let names = |list: &RoleList| names_of(&roles, list);
        let (root, categories) = layout_entries(&layout, &names).unwrap();
        let ids = |entries: &[ChannelEntry]| -> Vec<u64> {
            entries
                .iter()
                .filter_map(|c| c.id.map(ChannelId::get))
                .collect()
        };
        assert_eq!(ids(&root), [3]);
        assert_eq!(categories.len(), 1);
        assert_eq!(categories[0].id, category);
        assert_eq!(ids(&categories[0].channels), [1, 2]);
        let view = |own: &OwnSettings<RoleNames>| {
            let list = own.allowed.get(ChannelAction::View).own();
            list.map(|names| names.as_slice().iter().map(|n| n.to_string()).collect())
        };
        assert_eq!(view(&root[0].settings.own), Some(Vec::new()));
        let everyone = Some(vec!["Tout le monde".to_owned()]);
        assert_eq!(view(&categories[0].own), everyone);
        assert_eq!(view(&categories[0].channels[0].settings.own), None);
    }

    #[test]
    fn unknown_channel_has_no_message() {
        let id = ChannelId::new(4).unwrap();
        let counts = StoreFacts {
            messages: HashMap::from([(id, 3)]),
            ..StoreFacts::default()
        };
        assert_eq!(counts.message_count(id), 3);
        assert_eq!(counts.message_count(ChannelId::new(5).unwrap()), 0);
    }
}
