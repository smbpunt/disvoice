//! Fichier des journaux du client, dans son dossier de données. Au
//! lancement, un fichier devenu trop gros est mis de côté (il remplace le
//! précédent) : au plus deux fichiers, sans croissance sans fin.

use std::fs::{File, OpenOptions};
use std::path::{Path, PathBuf};

/// Nom du fichier des journaux dans le dossier du client.
pub const LOG_FILE: &str = "disvoice.log";

/// Nom du fichier mis de côté au lancement.
const PREVIOUS_LOG_FILE: &str = "disvoice.log.1";

/// Taille au-delà de laquelle le fichier est mis de côté au lancement.
const MAX_LOG_SIZE: u64 = 5 * 1024 * 1024;

/// Chemin du fichier des journaux dans le dossier du client `dir`.
pub fn log_file(dir: &Path) -> PathBuf {
    dir.join(LOG_FILE)
}

/// Un fichier de cette taille doit-il être mis de côté au lancement ?
fn needs_rotation(size: u64) -> bool {
    size > MAX_LOG_SIZE
}

/// Ouvre le fichier des journaux en ajout, après avoir créé le dossier et
/// mis de côté un fichier trop gros. Appel bloquant, à faire au lancement.
pub fn open_log_file(dir: &Path) -> std::io::Result<File> {
    std::fs::create_dir_all(dir)?;
    let path = log_file(dir);
    let size = std::fs::metadata(&path).map_or(0, |metadata| metadata.len());
    if needs_rotation(size) {
        std::fs::rename(&path, dir.join(PREVIOUS_LOG_FILE))?;
    }
    OpenOptions::new().create(true).append(true).open(path)
}

#[cfg(test)]
mod tests {
    use std::io::Write as _;

    use super::*;

    #[test]
    fn only_oversized_files_are_rotated() {
        assert!(!needs_rotation(0));
        assert!(!needs_rotation(MAX_LOG_SIZE));
        assert!(needs_rotation(MAX_LOG_SIZE + 1));
    }

    #[test]
    fn small_file_is_appended_to() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("disvoice");
        open_log_file(&data).unwrap().write_all(b"un\n").unwrap();
        open_log_file(&data).unwrap().write_all(b"deux\n").unwrap();
        let text = std::fs::read_to_string(log_file(&data)).unwrap();
        assert_eq!(text, "un\ndeux\n");
        assert!(!data.join(PREVIOUS_LOG_FILE).exists());
    }

    #[test]
    fn oversized_file_is_set_aside_at_launch() {
        let dir = tempfile::tempdir().unwrap();
        let big = vec![b'x'; usize::try_from(MAX_LOG_SIZE).unwrap() + 1];
        std::fs::write(dir.path().join(PREVIOUS_LOG_FILE), b"ancien").unwrap();
        std::fs::write(log_file(dir.path()), &big).unwrap();
        open_log_file(dir.path())
            .unwrap()
            .write_all(b"neuf\n")
            .unwrap();
        let current = std::fs::read_to_string(log_file(dir.path())).unwrap();
        assert_eq!(current, "neuf\n");
        let previous = std::fs::metadata(dir.path().join(PREVIOUS_LOG_FILE)).unwrap();
        assert_eq!(previous.len(), MAX_LOG_SIZE + 1);
    }
}
