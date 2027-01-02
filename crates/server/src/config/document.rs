//! Configuration document version 3: the whole administrable state of the
//! server (F76), validated at construction.

use std::collections::HashSet;
use std::hash::Hash;

use disvoice_protocol::{
    BanExpiry, CategoryId, CategoryName, ChannelId, ChannelName, ChannelType, FeatureState,
    GifLibraryState, PriorityAttenuation, ProfileFeatures, PublicKey, Retention, RoleName,
    RoleNameKey, ServerName, StorageLimits, VideoLimits,
};

use super::{MaxUsers, NetworkConfig};
use crate::channel_settings::{DefaultSettings, OwnSettings, resolve};
use crate::link_preview::domains::DomainLists;
use crate::playback::settings::PlaybackSettings;
use crate::server_info::DirectFeatures;

mod roles;

pub(crate) use roles::{Renames, RoleEntry, RoleSettings, RolesError, has_own_rights, recognized};

/// Only version of the file format accepted by the engine.
pub(crate) const SUPPORTED_VERSION: i64 = 3;

/// Server settings that can be changed live.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ServerSettings {
    /// Server name.
    pub(crate) name: ServerName,
    /// Maximum number of connected users.
    pub(crate) max_users: MaxUsers,
    /// Limits of the videos, one set for the whole server (F125, F470, F472,
    /// F473).
    pub(crate) video: VideoLimits,
    /// How much a priority speaker lowers the others, for the whole server
    /// (F437).
    pub(crate) priority_attenuation: PriorityAttenuation,
    /// Maximum size of a file and quotas, section `[storage]` (F259).
    pub(crate) storage: StorageLimits,
    /// Is the GIF library enabled, section `[storage]` (F252)?
    pub(crate) gif_library: GifLibraryState,
    /// Parts of the profile enabled, section `[profile]` (F312).
    pub(crate) profile: ProfileFeatures,
    /// Direct messages and groups enabled, section `[direct_messages]`
    /// (F367).
    pub(crate) direct: DirectFeatures,
    /// How long the direct messages are kept, `keep` of section
    /// `[direct_messages]` (F367, F368).
    pub(crate) direct_keep: Retention,
    /// Is the picture of the server enabled, `server_photo` next to the name
    /// (F366, F367)?
    pub(crate) server_photo: FeatureState,
    /// Are the link previews enabled, `enabled` of `[link_previews]`
    /// (F399)?
    pub(crate) link_previews: FeatureState,
    /// Music and videos, section `[playback]` (F542, F545).
    pub(crate) playback: PlaybackSettings,
}

/// Ban of a public key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct BanEntry {
    /// Banned key.
    pub(crate) public_key: PublicKey,
    /// Permanent or absolute end date.
    pub(crate) expiry: BanExpiry,
}

/// Roles of a list, by their names, as the file quotes them: each once, in the
/// order of the names, so that two lists that say the same are equal.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct RoleNames(Vec<RoleName>);

impl RoleNames {
    /// These roles.
    pub(crate) fn new(names: impl IntoIterator<Item = RoleName>) -> Self {
        let mut names: Vec<RoleName> = names.into_iter().collect();
        names.sort_by(|one, other| one.as_str().cmp(other.as_str()));
        names.dedup();
        Self(names)
    }

    /// Their names.
    pub(crate) fn as_slice(&self) -> &[RoleName] {
        &self.0
    }
}

/// Settings of the server, as the file writes them.
pub(crate) type NamedDefaults = DefaultSettings<RoleNames>;

/// Settings of a category or of a channel, as the file writes them.
pub(crate) type NamedOwn = OwnSettings<RoleNames>;

/// What a channel is and how it is set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ChannelSettings {
    /// Voice or text.
    pub(crate) channel_type: ChannelType,
    /// Its settings; what it does not have follows its category or the server.
    pub(crate) own: NamedOwn,
}

/// Channel of the document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ChannelEntry {
    /// Stable identifier; `None`: channel to create, the server will assign
    /// the identifier.
    pub(crate) id: Option<ChannelId>,
    /// Displayed name.
    pub(crate) name: ChannelName,
    /// Type and settings.
    pub(crate) settings: ChannelSettings,
}

/// Category of the document and its channels, in display order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CategoryEntry {
    /// Stable identifier; `None`: category to create.
    pub(crate) id: Option<CategoryId>,
    /// Displayed name.
    pub(crate) name: CategoryName,
    /// Its settings.
    pub(crate) own: NamedOwn,
    /// Channels of the category, in order.
    pub(crate) channels: Vec<ChannelEntry>,
}

/// Raw content of a document, before validation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DocumentParts {
    /// Name, maximum users, limits.
    pub(crate) settings: ServerSettings,
    /// Roles, the highest first (F618).
    pub(crate) roles: Vec<RoleEntry>,
    /// Settings that every channel follows, section `[defaults]` (F604, F611).
    pub(crate) defaults: NamedDefaults,
    /// Address and ports, applied at restart only (F79).
    pub(crate) network: NetworkConfig,
    /// Domains allowed and blocked for the link previews, `allowed_domains`
    /// and `blocked_domains` of `[link_previews]` (F398).
    pub(crate) preview_domains: DomainLists,
    /// Public keys of the admins.
    pub(crate) admins: Vec<PublicKey>,
    /// Bans.
    pub(crate) bans: Vec<BanEntry>,
    /// Channels outside any category, displayed before the categories.
    pub(crate) channels: Vec<ChannelEntry>,
    /// Categories, in order.
    pub(crate) categories: Vec<CategoryEntry>,
}

/// Internal inconsistency of a document.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub(crate) enum DocumentError {
    /// A key appears twice in `admins`.
    #[error("la clé {0} apparaît deux fois dans admins")]
    DuplicateAdmin(PublicKey),
    /// A key is banned twice.
    #[error("la clé {0} apparaît dans deux blocs [[bans]]")]
    DuplicateBan(PublicKey),
    /// Two channels carry the same identifier (F77).
    #[error("l'identifiant de canal {0} apparaît deux fois")]
    DuplicateChannelId(ChannelId),
    /// Two categories carry the same identifier (F77).
    #[error("l'identifiant de catégorie {0} apparaît deux fois")]
    DuplicateCategoryId(CategoryId),
    /// Identical WebSocket and audio ports.
    #[error("websocket_port et audio_port doivent être différents")]
    SamePorts,
    /// Roles, or a list that quotes them (F618).
    #[error(transparent)]
    Roles(#[from] RolesError),
}

/// Refuses identical ports; 0 lets the system choose each one.
pub(super) fn check_ports(network: &NetworkConfig) -> Result<(), DocumentError> {
    if network.websocket_port != 0 && network.websocket_port == network.audio_port {
        return Err(DocumentError::SamePorts);
    }
    Ok(())
}

/// Complete administrable state of the server, consistent by construction:
/// no duplicate identifier, admin or ban, distinct ports, roles that make a
/// whole and lists that only quote those that may be there.
/// The content is boxed: the document travels in `enum`s (mirror
/// decisions) which thus stay small.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ConfigDocument {
    parts: Box<DocumentParts>,
}

impl ConfigDocument {
    /// Validates and builds the document.
    pub(crate) fn new(mut parts: DocumentParts) -> Result<Self, DocumentError> {
        check_ports(&parts.network)?;
        first_duplicate(parts.admins.iter().copied())
            .map_or(Ok(()), |key| Err(DocumentError::DuplicateAdmin(key)))?;
        first_duplicate(parts.bans.iter().map(|ban| ban.public_key))
            .map_or(Ok(()), |key| Err(DocumentError::DuplicateBan(key)))?;
        first_duplicate(parts.categories.iter().filter_map(|category| category.id))
            .map_or(Ok(()), |id| Err(DocumentError::DuplicateCategoryId(id)))?;
        let channel_ids = all_channels(&parts.channels, &parts.categories).filter_map(|c| c.id);
        first_duplicate(channel_ids)
            .map_or(Ok(()), |id| Err(DocumentError::DuplicateChannelId(id)))?;
        roles::settle(&mut parts)?;
        Ok(Self {
            parts: Box::new(parts),
        })
    }

    /// Roles, the highest first.
    pub(crate) fn roles(&self) -> &[RoleEntry] {
        &self.parts.roles
    }

    /// The same document, its roles quoted as `names` says, in the lists and as
    /// parents: to compare it with one where they have these names.
    pub(crate) fn requoted(&self, names: &Renames) -> Self {
        let named = |name: &RoleName| Some(names.get(&name.key()).unwrap_or(name).clone());
        let mut document = self.clone();
        roles::requote(&mut document.parts, named);
        document
    }

    /// The same document, where nothing quotes the roles of these names.
    pub(crate) fn unquoted(&self, names: &[RoleNameKey]) -> Self {
        let named = |name: &RoleName| (!names.contains(&name.key())).then(|| name.clone());
        let mut document = self.clone();
        roles::requote(&mut document.parts, named);
        document
    }

    /// The same document, its roles themselves named as `names` says; refused if
    /// two of them then have the same name.
    pub(crate) fn renamed(&self, names: &Renames) -> Result<Self, DocumentError> {
        let mut parts = self.requoted(names).parts;
        for role in &mut parts.roles {
            if let Some(name) = names.get(&role.name.key()) {
                role.name = name.clone();
            }
        }
        Self::new(*parts)
    }

    /// The same document, where a role without identifier has the one of `known`
    /// that it is (F618).
    pub(crate) fn identified(&self, known: &[RoleEntry]) -> Self {
        let mut document = self.clone();
        let ranks = recognized(known, self.roles());
        for (role, rank) in document.parts.roles.iter_mut().zip(ranks) {
            let same = rank.and_then(|rank| known.get(rank)?.id);
            role.id = role.id.or(same);
        }
        document
    }

    /// Settings that every channel follows.
    pub(crate) fn defaults(&self) -> &NamedDefaults {
        &self.parts.defaults
    }

    /// Name, maximum users, limits.
    pub(crate) fn settings(&self) -> &ServerSettings {
        &self.parts.settings
    }

    /// Address and ports.
    pub(crate) fn network(&self) -> &NetworkConfig {
        &self.parts.network
    }

    /// Domains allowed and blocked for the link previews (F398).
    pub(crate) fn preview_domains(&self) -> &DomainLists {
        &self.parts.preview_domains
    }

    /// Public keys of the admins.
    pub(crate) fn admins(&self) -> &[PublicKey] {
        &self.parts.admins
    }

    /// Bans.
    pub(crate) fn bans(&self) -> &[BanEntry] {
        &self.parts.bans
    }

    /// Channels outside any category.
    pub(crate) fn channels(&self) -> &[ChannelEntry] {
        &self.parts.channels
    }

    /// Categories and their channels.
    pub(crate) fn categories(&self) -> &[CategoryEntry] {
        &self.parts.categories
    }

    /// The channel of this identifier.
    pub(crate) fn channel(&self, id: ChannelId) -> Option<&ChannelEntry> {
        let mut channels = all_channels(self.channels(), self.categories());
        channels.find(|channel| channel.id == Some(id))
    }

    /// How long the files, then the messages, of each channel that has an
    /// identifier are kept, whatever says so.
    pub(crate) fn retentions(&self) -> impl Iterator<Item = (ChannelId, (Retention, Retention))> {
        let outside = self.channels().iter().map(|channel| (None, channel));
        let inside = self.categories().iter().flat_map(|category| {
            let channels = category.channels.iter();
            channels.map(move |channel| (Some(&category.own), channel))
        });
        let defaults = self.defaults();
        outside
            .chain(inside)
            .filter_map(move |(category, channel)| {
                let own = &channel.settings.own;
                let (files, _) = resolve(
                    &defaults.keep_files,
                    category.map(|category| &category.keep_files),
                    Some(&own.keep_files),
                );
                let (messages, _) = resolve(
                    &defaults.keep_messages,
                    category.map(|category| &category.keep_messages),
                    Some(&own.keep_messages),
                );
                Some((channel.id?, (*files, *messages)))
            })
    }
}

/// All channels, outside any category first, then category by category.
pub(crate) fn all_channels<'a>(
    channels: &'a [ChannelEntry],
    categories: &'a [CategoryEntry],
) -> impl Iterator<Item = &'a ChannelEntry> {
    channels
        .iter()
        .chain(categories.iter().flat_map(|category| &category.channels))
}

/// First element already seen in the sequence.
fn first_duplicate<T: Eq + Hash + Copy>(items: impl Iterator<Item = T>) -> Option<T> {
    let mut seen = HashSet::new();
    items.into_iter().find(|item| !seen.insert(*item))
}
