//! Imported themes on the disk (F503, F504), outside the engine task: the
//! screen is published only once the model has the outcome.

use std::sync::Arc;

use super::Engine;
use super::execute::blocking;
use crate::app::command::Command;
use crate::app::themes::disk;
use crate::app::themes::import::PreparedTheme;
use crate::app::themes::library::ImportedId;

impl Engine {
    /// Writes a theme, in place of the one of the same name.
    pub(super) async fn save_theme(&mut self, theme: Arc<PreparedTheme>) -> Vec<Command> {
        let dir = self.data_dir.clone();
        let written = Arc::clone(&theme);
        let result = blocking(move || disk::save(&dir, &written)).await;
        if let Err(error) = &result {
            tracing::warn!("imported theme not written: {error}");
        }
        self.model.theme_saved(&theme, result)
    }

    pub(super) async fn forget_theme(&mut self, id: ImportedId) -> Vec<Command> {
        let dir = self.data_dir.clone();
        let result = blocking(move || disk::forget(&dir, id)).await;
        if let Err(error) = &result {
            tracing::warn!("imported theme not erased: {error}");
        }
        self.model.theme_forgotten(id, result)
    }

    /// Reads the image of the theme just chosen, before it is shown. Not read
    /// for a reason that may pass, the theme applies without it until it is
    /// chosen again.
    pub(super) async fn read_theme_picture(&mut self, id: ImportedId) {
        let dir = self.data_dir.clone();
        match blocking(move || disk::read_picture(&dir, id)).await {
            Ok(read) => self.model.theme_picture_read(id, read),
            Err(error) => tracing::warn!("image of an imported theme not read: {error}"),
        }
    }
}
