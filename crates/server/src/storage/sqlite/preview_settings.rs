//! Settings of the link previews (migration 0022): `settings.link_previews`
//! and the table `link_preview_domains`, each list in its order.

use disvoice_protocol::{FeatureState, PreviewDomain, PreviewDomains};
use rusqlite::{OptionalExtension, params};

use super::profile_parts::{feature_from_sql, feature_to_sql};
use super::{SqliteStore, decode};
use crate::link_preview::domains::DomainLists;
use crate::link_preview::settings::{
    PreviewSettings, PreviewSettingsReader, PreviewSettingsWriter,
};
use crate::storage::StoreError;

/// Names of the lists in the table.
const ALLOWED: &str = "allowed";
const BLOCKED: &str = "blocked";

impl SqliteStore {
    /// Are the link previews enabled? A database not initialized yet has
    /// no preview to show.
    pub(super) fn preview_state(&self) -> Result<FeatureState, StoreError> {
        let state: Option<String> = self
            .connection
            .query_row(
                "SELECT link_previews FROM settings WHERE id = 1",
                [],
                |row| row.get(0),
            )
            .optional()?;
        state.map_or(Ok(FeatureState::Disabled), |state| feature_from_sql(&state))
    }

    fn preview_domains(&self, list: &str) -> Result<PreviewDomains, StoreError> {
        let mut statement = self.connection.prepare_cached(
            "SELECT domain FROM link_preview_domains WHERE list = ?1 ORDER BY position",
        )?;
        let rows = statement.query_map([list], |row| row.get::<_, String>(0))?;
        let mut domains = Vec::new();
        for domain in rows {
            domains.push(decode(PreviewDomain::new(domain?))?);
        }
        decode(PreviewDomains::new(domains))
    }
}

impl PreviewSettingsReader for SqliteStore {
    fn preview_settings(&self) -> Result<PreviewSettings, StoreError> {
        let domains = DomainLists {
            allowed: self.preview_domains(ALLOWED)?,
            blocked: self.preview_domains(BLOCKED)?,
        };
        Ok(PreviewSettings::new(self.preview_state()?, domains))
    }
}

impl PreviewSettingsWriter for SqliteStore {
    fn set_preview_state(&mut self, state: FeatureState) -> Result<(), StoreError> {
        self.connection.execute(
            "UPDATE settings SET link_previews = ?1 WHERE id = 1",
            [feature_to_sql(state)],
        )?;
        Ok(())
    }

    fn set_preview_domains(&mut self, domains: &DomainLists) -> Result<(), StoreError> {
        let transaction = self.connection.savepoint()?;
        transaction.execute("DELETE FROM link_preview_domains", [])?;
        for (list, domains) in [(ALLOWED, &domains.allowed), (BLOCKED, &domains.blocked)] {
            for (position, domain) in domains.as_slice().iter().enumerate() {
                transaction.execute(
                    "INSERT INTO link_preview_domains (list, position, domain)
                     VALUES (?1, ?2, ?3)",
                    params![list, decode(i64::try_from(position))?, domain.as_str()],
                )?;
            }
        }
        transaction.commit()?;
        Ok(())
    }
}
