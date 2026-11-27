//! Écriture atomique de fichiers locaux.

use std::io::Write;
use std::path::Path;

/// Visibilité d'un fichier écrit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Visibility {
    /// Lisible par le seul propriétaire (secret).
    Private,
    /// Droits par défaut.
    Default,
}

/// Écrit `contents` dans un fichier temporaire voisin puis le renomme :
/// le fichier n'est jamais vu à moitié écrit.
pub(crate) fn write_atomic(
    path: &Path,
    contents: &[u8],
    visibility: Visibility,
) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let temporary = path.with_extension("tmp");
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    if visibility == Visibility::Private {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    #[cfg(not(unix))]
    let _ = visibility;
    let mut file = options.open(&temporary)?;
    file.write_all(contents)?;
    file.sync_all()?;
    std::fs::rename(&temporary, path)
}
