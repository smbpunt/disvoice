//! Imported themes (F503, F504) and copies of the servers' themes (F509) on
//! the disk, outside the engine task: the screen is published only once the
//! model has the outcome.

use std::sync::Arc;

use disvoice_protocol::ThemeId;

use super::Engine;
use super::execute::blocking;
use crate::address::ServerAddress;
use crate::app::command::Command;
use crate::app::model::bodies::drawn::Messages;
use crate::app::themes::disk;
use crate::app::themes::import::PreparedTheme;
use crate::app::themes::library::ImportedId;
use crate::app::themes::server;
use crate::app::themes::server::disk::DiskChange;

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

    /// Reads the image of the theme of the server just displayed, before it is
    /// shown. Not read for a reason that may pass, the theme applies without it
    /// until the server is displayed again.
    pub(super) async fn read_server_theme_picture(&mut self, address: ServerAddress, id: ThemeId) {
        let dir = self.data_dir.clone();
        let of = address.clone();
        match blocking(move || server::disk::read_picture(&dir, &of, id)).await {
            Ok(read) => self.model.server_theme_picture_read(address, id, read),
            Err(error) => tracing::warn!("image of a server's theme not read: {error}"),
        }
    }

    /// Writes or erases the copy of the theme of a server. Refused, the copy
    /// in memory still applies, and the server is asked again at the next
    /// launch.
    pub(super) async fn server_theme_disk(&mut self, change: DiskChange) {
        let dir = self.data_dir.clone();
        if let Err(error) = blocking(move || server::disk::apply(&dir, &change)).await {
            tracing::warn!("copy of a server's theme not written: {error}");
        }
    }

    /// The themes follow what has just changed (F509), before the screen is
    /// published: an image already on the disk is read here, so that a server
    /// comes back with its theme at once. Ends once nothing is left to do: each
    /// pass notes what it asks for, and none asks twice.
    pub(super) async fn follow_themes(&mut self) {
        loop {
            let spread = self.options.jitter.as_ref();
            let commands = self.model.settle_themes(&self.manager, spread);
            if commands.is_empty() {
                break;
            }
            // As any wake-up that has something done: the displayed messages
            // are drawn again.
            self.model.woken(Messages::Redrawn, &commands);
            self.execute(commands).await;
        }
    }
}
