//! Configuration document version 2: the whole administrable state of the
//! server (F76), validated at construction.

use std::collections::HashSet;
use std::hash::Hash;

use disvoice_protocol::{
    BanExpiry, Bitrate, CategoryId, CategoryName, ChannelAudience, ChannelFormatting, ChannelId,
    ChannelKind, ChannelName, FeatureState, GifLibraryState, HistoryMode, PriorityAttenuation,
    ProfileFeatures, PublicKey, Retention, ServerName, StorageLimits, VideoLimits,
};

use super::{MaxUsers, NetworkConfig};
use crate::link_preview::domains::DomainLists;
use crate::playback::settings::PlaybackSettings;
use crate::server_info::DirectFeatures;

/// Only version of the file format accepted by the engine.
pub(crate) const SUPPORTED_VERSION: i64 = 2;

/// Server settings that can be changed live.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ServerSettings {
    /// Server name.
    pub(crate) name: ServerName,
    /// Maximum number of connected users.
    pub(crate) max_users: MaxUsers,
    /// Bitrate of new voice channels.
    pub(crate) default_bitrate: Bitrate,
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

/// Own settings of a channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ChannelSettings {
    /// Text, or voice with its bitrate and its rights to share, to send a
    /// webcam and to launch music or a video.
    pub(crate) kind: ChannelKind,
    /// Full history or since arrival.
    pub(crate) history: HistoryMode,
    /// Everyone, or reserved to admins.
    pub(crate) audience: ChannelAudience,
    /// Formatted or raw text (F199).
    pub(crate) formatting: ChannelFormatting,
    /// Who sends files (F236).
    pub(crate) files: disvoice_protocol::FilePolicy,
    /// How long its files are kept (F258).
    pub(crate) keep_files: Retention,
    /// How long its messages are kept (F258).
    pub(crate) keep_messages: Retention,
}

/// Channel of the document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ChannelEntry {
    /// Stable identifier; `None`: channel to create, the server will assign
    /// the identifier.
    pub(crate) id: Option<ChannelId>,
    /// Displayed name.
    pub(crate) name: ChannelName,
    /// Type, bitrate, history, access.
    pub(crate) settings: ChannelSettings,
}

/// Category of the document and its channels, in display order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CategoryEntry {
    /// Stable identifier; `None`: category to create.
    pub(crate) id: Option<CategoryId>,
    /// Displayed name.
    pub(crate) name: CategoryName,
    /// Channels of the category, in order.
    pub(crate) channels: Vec<ChannelEntry>,
}

/// Raw content of a document, before validation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DocumentParts {
    /// Name, maximum users, default bitrate.
    pub(crate) settings: ServerSettings,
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
}

/// Complete administrable state of the server, consistent by construction:
/// no duplicate identifier, admin or ban, distinct ports.
/// The content is boxed: the document travels in `enum`s (mirror
/// decisions) which thus stay small.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ConfigDocument {
    parts: Box<DocumentParts>,
}

impl ConfigDocument {
    /// Validates and builds the document.
    pub(crate) fn new(parts: DocumentParts) -> Result<Self, DocumentError> {
        let network = &parts.network;
        if network.websocket_port != 0 && network.websocket_port == network.audio_port {
            return Err(DocumentError::SamePorts);
        }
        first_duplicate(parts.admins.iter().copied())
            .map_or(Ok(()), |key| Err(DocumentError::DuplicateAdmin(key)))?;
        first_duplicate(parts.bans.iter().map(|ban| ban.public_key))
            .map_or(Ok(()), |key| Err(DocumentError::DuplicateBan(key)))?;
        first_duplicate(parts.categories.iter().filter_map(|category| category.id))
            .map_or(Ok(()), |id| Err(DocumentError::DuplicateCategoryId(id)))?;
        let channel_ids = all_channels(&parts.channels, &parts.categories).filter_map(|c| c.id);
        first_duplicate(channel_ids)
            .map_or(Ok(()), |id| Err(DocumentError::DuplicateChannelId(id)))?;
        Ok(Self {
            parts: Box::new(parts),
        })
    }

    /// Name, maximum users, default bitrate.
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
