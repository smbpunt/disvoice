//! Theme of the server in memory, like in SQLite; its identifier comes from
//! a counter, never reused.

use disvoice_protocol::{ThemeId, ThemeValues};

use super::MemoryStore;
use crate::files::BlobHash;
use crate::server_theme::{ServerThemeReader, ServerThemeWriter, StoredBackground, StoredTheme};
use crate::storage::StoreError;

/// The theme and the number of those given so far.
#[derive(Debug, Clone, Default)]
pub(super) struct MemoryTheme {
    current: Option<StoredTheme>,
    given: u128,
}

impl MemoryStore {
    /// Is this content the background image of the theme of the server?
    pub(super) fn is_theme_background(&self, hash: &BlobHash) -> bool {
        let background = self
            .server_theme
            .current
            .as_ref()
            .and_then(|theme| theme.background.as_ref());
        background.is_some_and(|background| background.content == *hash)
    }
}

impl ServerThemeReader for MemoryStore {
    fn server_theme_id(&self) -> Result<Option<ThemeId>, StoreError> {
        Ok(self.server_theme.current.as_ref().map(|theme| theme.id))
    }

    fn server_theme(&self) -> Result<Option<StoredTheme>, StoreError> {
        Ok(self.server_theme.current.clone())
    }
}

impl ServerThemeWriter for MemoryStore {
    fn put_server_theme(
        &mut self,
        values: &ThemeValues,
        background: Option<&StoredBackground>,
    ) -> Result<ThemeId, StoreError> {
        self.server_theme.given += 1;
        let id = ThemeId::from_bytes(self.server_theme.given.to_be_bytes());
        self.server_theme.current = Some(StoredTheme {
            id,
            values: values.clone(),
            background: background.cloned(),
        });
        Ok(id)
    }

    fn clear_server_theme(&mut self) -> Result<bool, StoreError> {
        Ok(self.server_theme.current.take().is_some())
    }
}
