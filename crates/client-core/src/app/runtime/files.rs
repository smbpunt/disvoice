//! Fichiers du client lus au lancement, et relus à l'import d'une
//! identité (mots de passe). Appels bloquants, hors des tâches Tokio.

use super::LaunchError;
use crate::app::audio_prefs::{AudioPrefs, AudioPrefsError};
use crate::app::interface_prefs::InterfacePrefs;
use crate::app::library::Library;
use crate::identity::Identity;
use crate::known_servers::KnownServers;
use crate::passwords::SavedPasswords;
use crate::server_list::ServerList;

/// Fichiers lus au lancement.
pub(super) struct Loaded {
    pub(super) identity: Identity,
    pub(super) known: KnownServers,
    pub(super) saved: ServerList,
    pub(super) passwords: SavedPasswords,
    pub(super) prefs: AudioPrefs,
    /// Réglages audio illisibles, remplacés par ceux par défaut.
    pub(super) prefs_error: Option<AudioPrefsError>,
    /// Réglages d'interface (F161, F186).
    pub(super) interface: InterfacePrefs,
    /// Rangement de « Vos serveurs » (F179).
    pub(super) library: Library,
}

/// Lit les fichiers du client (appel bloquant) ; des réglages audio
/// illisibles sont remplacés par les valeurs par défaut, avec l'erreur, et
/// des mots de passe illisibles par aucun (ils seront redemandés).
pub(super) fn load_files(dir: &std::path::Path) -> Result<Loaded, LaunchError> {
    let (identity, _) = Identity::load_or_create(dir)?;
    let (prefs, prefs_error) = match AudioPrefs::load(dir) {
        Ok(prefs) => (prefs, None),
        Err(error) => (AudioPrefs::default(), Some(error)),
    };
    Ok(Loaded {
        identity,
        known: KnownServers::load(dir)?,
        saved: ServerList::load(dir)?,
        passwords: load_passwords(dir),
        prefs,
        prefs_error,
        interface: InterfacePrefs::load_or_default(dir),
        library: Library::load_or_default(dir),
    })
}

/// Mots de passe gardés (F130) ; un fichier illisible n'empêche pas le
/// lancement : les mots de passe seront redemandés. Appel bloquant.
pub(super) fn load_passwords(dir: &std::path::Path) -> SavedPasswords {
    SavedPasswords::load(dir).unwrap_or_else(|error| {
        tracing::warn!("{error}");
        SavedPasswords::empty(dir)
    })
}
