//! Client files read at launch, and read back on the import of an
//! identity (passwords). Blocking calls, outside Tokio tasks.

use super::LaunchError;
use crate::app::audio_prefs::{AudioPrefs, AudioPrefsError};
use crate::app::interface_prefs::InterfacePrefs;
use crate::app::library::Library;
use crate::app::server_photos::{ServerPhotos, disk};
use crate::app::themes::server::ServerCopies;
use crate::app::themes::{self, Themes};
use crate::identity::Identity;
use crate::known_servers::KnownServers;
use crate::notify::NotificationPrefs;
use crate::passwords::SavedPasswords;
use crate::server_list::ServerList;

/// Files read at launch.
pub(super) struct Loaded {
    pub(super) identity: Identity,
    pub(super) known: KnownServers,
    pub(super) saved: ServerList,
    pub(super) passwords: SavedPasswords,
    pub(super) prefs: AudioPrefs,
    /// Unreadable audio settings, replaced by the default ones.
    pub(super) prefs_error: Option<AudioPrefsError>,
    /// Interface settings (F161, F186).
    pub(super) interface: InterfacePrefs,
    /// The themes: those embedded in the client (F493), then the imported
    /// ones (F503) and the copies of those of the servers (F509).
    pub(super) themes: Themes,
    /// Arrangement of "Your servers" (F179).
    pub(super) library: Library,
    /// Notification settings and levels (F342, F349).
    pub(super) notifications: NotificationPrefs,
    /// The last picture of each server of the list (F363).
    pub(super) server_photos: ServerPhotos,
}

/// Reads the client files (blocking call); unreadable audio settings
/// are replaced by the default values, with the error, and
/// unreadable passwords by none (they will be asked again).
pub(super) fn load_files(dir: &std::path::Path) -> Result<Loaded, LaunchError> {
    let (identity, _) = Identity::load_or_create(dir)?;
    let (prefs, prefs_error) = match AudioPrefs::load(dir) {
        Ok(prefs) => (prefs, None),
        Err(error) => (AudioPrefs::default(), Some(error)),
    };
    let saved = ServerList::load(dir)?;
    let listed: Vec<_> = saved.iter().map(|server| server.address.clone()).collect();
    let interface = InterfacePrefs::load_or_default(dir);
    let imported = themes::disk::load(dir, interface.theme);
    let of_servers = ServerCopies::loaded(themes::server::disk::load(dir, &listed));
    Ok(Loaded {
        identity,
        known: KnownServers::load(dir)?,
        server_photos: ServerPhotos::loaded(disk::load(dir, &listed)),
        saved,
        passwords: load_passwords(dir),
        prefs,
        prefs_error,
        themes: Themes::load()?
            .with_imported(imported)
            .with_servers(of_servers),
        interface,
        library: Library::load_or_default(dir),
        notifications: NotificationPrefs::load_or_default(dir),
    })
}

/// Saved passwords (F130); an unreadable file does not prevent
/// launch: the passwords will be asked again. Blocking call.
pub(super) fn load_passwords(dir: &std::path::Path) -> SavedPasswords {
    SavedPasswords::load(dir).unwrap_or_else(|error| {
        tracing::warn!("{error}");
        SavedPasswords::empty(dir)
    })
}
