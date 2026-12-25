//! Writing of the client files, outside the async tasks: server list,
//! settings, arrangement, pictures of the servers.

use super::Engine;
use super::execute::translated;
use crate::app::audio_prefs::AudioPrefs;
use crate::app::interface_prefs::InterfacePrefs;
use crate::app::library::Library;
use crate::app::server_photos::{DiskChange, disk};
use crate::i18n::{ErrorText, SavedFile};
use crate::notify::{NotificationPrefs, NotificationPrefsError};
use crate::server_list::ServerList;

impl Engine {
    /// Saves the list outside the async task (F05).
    pub(super) async fn save_servers(&mut self, list: ServerList) {
        let dir = self.data_dir.clone();
        let saved = translated(
            move || list.save(&dir),
            |error, lang| ErrorText::ServerList(error).text(lang),
        );
        if let Err(error) = saved.await {
            self.model.save_failed(SavedFile::Servers, &error);
        }
    }

    /// Saves the audio settings outside the async task.
    pub(super) async fn save_audio(&mut self, prefs: AudioPrefs) {
        let dir = self.data_dir.clone();
        let saved = translated(
            move || prefs.save(&dir),
            |error, lang| ErrorText::AudioPrefs(error).text(lang),
        );
        if let Err(error) = saved.await {
            self.model.save_failed(SavedFile::Audio, &error);
        }
    }

    /// Saves the interface settings outside the async task
    /// (F161, F186).
    pub(super) async fn save_interface(&mut self, prefs: InterfacePrefs) {
        let dir = self.data_dir.clone();
        let saved = translated(
            move || prefs.save(&dir),
            |error, lang| ErrorText::InterfacePrefs(error).text(lang),
        );
        if let Err(error) = saved.await {
            self.model.save_failed(SavedFile::Interface, &error);
        }
    }

    /// Saves the notification settings and levels outside the async
    /// task, in the client folder only: never sent to a server (F342).
    pub(super) async fn save_notifications(&mut self, prefs: NotificationPrefs) {
        let dir = self.data_dir.clone();
        let saved = translated(
            move || prefs.save(&dir),
            |error: &NotificationPrefsError, _| error.to_string(),
        );
        if let Err(error) = saved.await {
            self.model.save_failed(SavedFile::Notifications, &error);
        }
    }

    /// Saves the arrangement of "Your servers" outside the async
    /// task, in the client folder only (F179).
    pub(super) async fn save_library(&mut self, library: Library) {
        let dir = self.data_dir.clone();
        let saved = translated(
            move || library.save(&dir),
            |error, lang| ErrorText::Library(error).text(lang),
        );
        if let Err(error) = saved.await {
            self.model.save_failed(SavedFile::Library, &error);
        }
    }

    /// The last picture of a server written or erased (F363); a failure
    /// costs only the picture shown before the next connection.
    pub(super) async fn server_photo_disk(&mut self, change: DiskChange) {
        let dir = self.data_dir.clone();
        let written = tokio::task::spawn_blocking(move || match change {
            DiskChange::Save(address, kept) => disk::save(&dir, &address, &kept),
            DiskChange::Forget(address) => disk::forget(&dir, &address),
        })
        .await;
        match written {
            Ok(Ok(())) => {}
            Ok(Err(error)) => tracing::warn!("server picture file not written: {error}"),
            Err(error) => tracing::warn!("server picture file task stopped: {error}"),
        }
    }
}
