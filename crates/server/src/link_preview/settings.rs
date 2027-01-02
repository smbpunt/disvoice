//! The settings of the link previews (F398, F399): enabled or not, and the
//! domains allowed and blocked (migration 0022). Read through
//! [`PreviewSettingsReader`], on the database thread, at the start of a
//! demand and again in the transaction that writes its preview; the lists
//! are read apart from `server_settings()`, read again at each broadcast.

use disvoice_protocol::{FeatureState, LinkPreviewSettings, PreviewHost};

use super::domains::DomainLists;
use crate::storage::StoreError;

/// Settings of the link previews.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct PreviewSettings {
    state: FeatureState,
    domains: DomainLists,
}

impl PreviewSettings {
    /// The settings `state` with these lists.
    pub(crate) fn new(state: FeatureState, domains: DomainLists) -> Self {
        Self { state, domains }
    }

    /// Are the previews enabled?
    pub(crate) fn state(&self) -> FeatureState {
        self.state
    }

    /// The lists of domains.
    pub(crate) fn domains(&self) -> &DomainLists {
        &self.domains
    }

    /// May the link of this host have a preview (F398)?
    pub(crate) fn admits(&self, host: &PreviewHost) -> bool {
        self.domains.admits(host)
    }

    /// Is this host name in a blocked domain? Asked for the link and for
    /// every redirect and picture (F398).
    pub(crate) fn blocks(&self, name: &str) -> bool {
        self.domains.blocks(name)
    }

    /// The settings that the protocol carried.
    pub(crate) fn from_wire(settings: LinkPreviewSettings) -> Self {
        Self {
            state: settings.state,
            domains: DomainLists {
                allowed: settings.allowed_domains,
                blocked: settings.blocked_domains,
            },
        }
    }

    /// The settings as the protocol carries them (`link_preview_settings`).
    pub(crate) fn to_wire(&self) -> LinkPreviewSettings {
        LinkPreviewSettings {
            state: self.state,
            allowed_domains: self.domains.allowed.clone(),
            blocked_domains: self.domains.blocked.clone(),
        }
    }
}

/// Reading of the settings of the link previews.
pub(crate) trait PreviewSettingsReader {
    /// Current settings.
    fn preview_settings(&self) -> Result<PreviewSettings, StoreError>;
}

/// Writing of the settings of the link previews: by an admin from a client,
/// or by the configuration (`[link_previews]`).
pub(crate) trait PreviewSettingsWriter {
    /// Enables or disables the previews; nothing stored is erased (F399).
    fn set_preview_state(&mut self, state: FeatureState) -> Result<(), StoreError>;
    /// Replaces both lists of domains (F398).
    fn set_preview_domains(&mut self, domains: &DomainLists) -> Result<(), StoreError>;
}
