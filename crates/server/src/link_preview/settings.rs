//! The settings of the link previews as the pipeline reads them (F398,
//! F399): enabled or not, and the domains allowed and blocked. Read
//! through [`PreviewSettingsReader`], on the database thread, at the start
//! of a demand and again in the transaction that writes its preview.
//!
//! Until the settings live in the database (T148, migration 0022), the
//! storage gives them fixed: enabled, both lists empty; only the state can
//! be switched, for the tests.

use disvoice_protocol::{FeatureState, PreviewHost};

use crate::storage::StoreError;

/// Settings of the link previews.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PreviewSettings {
    state: FeatureState,
    allowed: Vec<String>,
    blocked: Vec<String>,
}

impl PreviewSettings {
    /// The settings of T146: `state`, no list.
    pub(crate) fn fixed(state: FeatureState) -> Self {
        Self {
            state,
            allowed: Vec::new(),
            blocked: Vec::new(),
        }
    }

    /// Are the previews enabled?
    pub(crate) fn state(&self) -> FeatureState {
        self.state
    }

    /// May the link of this host have a preview: no allowed list, or one of
    /// its domains, and none of the blocked ones (F398)? A link written
    /// with an address belongs to no domain.
    pub(crate) fn admits(&self, host: &PreviewHost) -> bool {
        let host = host.as_str();
        let allowed = self.allowed.is_empty() || self.allowed.iter().any(|d| within(host, d));
        allowed && !self.blocks(host)
    }

    /// Is this host name (lowercase ASCII, without a final dot) in a
    /// blocked domain? Asked for the link and for every redirect and
    /// picture (F398).
    pub(crate) fn blocks(&self, name: &str) -> bool {
        self.blocked.iter().any(|domain| within(name, domain))
    }
}

/// Is `host` the domain `domain` or one of its sub-domains?
fn within(host: &str, domain: &str) -> bool {
    host == domain
        || host
            .strip_suffix(domain)
            .is_some_and(|parent| parent.ends_with('.'))
}

/// Reading of the settings of the link previews.
pub(crate) trait PreviewSettingsReader {
    /// Current settings.
    fn preview_settings(&self) -> Result<PreviewSettings, StoreError>;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn host(name: &str) -> PreviewHost {
        PreviewHost::new(name).unwrap()
    }

    #[test]
    fn the_fixed_settings_admit_everything_and_block_nothing() {
        let settings = PreviewSettings::fixed(FeatureState::Enabled);
        assert!(settings.admits(&host("evil.example")));
        assert!(settings.admits(&host("93.184.216.34")));
        assert!(!settings.blocks("evil.example"));
        assert_eq!(settings.state(), FeatureState::Enabled);
    }

    #[test]
    fn a_domain_covers_its_sub_domains_only() {
        let settings = PreviewSettings {
            state: FeatureState::Enabled,
            allowed: vec!["example.com".into()],
            blocked: vec!["bad.example.com".into()],
        };
        assert!(settings.admits(&host("example.com")));
        assert!(settings.admits(&host("www.example.com")));
        assert!(!settings.admits(&host("notexample.com")));
        assert!(!settings.admits(&host("x.bad.example.com")));
        assert!(settings.blocks("bad.example.com"));
        assert!(!settings.blocks("example.com"));
    }
}
