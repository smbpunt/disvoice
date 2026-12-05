//! Fichier des journaux du client, dans son dossier de données. Au
//! lancement, un fichier devenu trop gros est mis de côté (il remplace le
//! précédent) : au plus deux fichiers, sans croissance sans fin. Le client
//! en relit la fin pour la vue des journaux (F64) et les joint à l'export de
//! débogage (F148).

use std::fs::{File, OpenOptions};
#[cfg(any(feature = "share", test))]
use std::io::{Read as _, Seek as _, SeekFrom};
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

/// Fichiers des journaux du client qui existent dans `dir`, le précédent
/// d'abord, pour l'export de débogage (F148). Appel bloquant.
#[cfg(feature = "share")]
pub(crate) fn log_files(dir: &Path) -> Vec<PathBuf> {
    [PREVIOUS_LOG_FILE, LOG_FILE]
        .into_iter()
        .map(|name| dir.join(name))
        .filter(|path| path.is_file())
        .collect()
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

/// Octets relus au plus à chaque lecture : la fin du fichier suffit pour
/// les dernières lignes affichées.
#[cfg(any(feature = "share", test))]
const TAIL_BYTES: u64 = 128 * 1024;

/// Lecture de la fin du fichier des journaux, ligne par ligne, au fil de
/// son remplissage (F64). Tenue par le moteur pendant que l'onglet est
/// ouvert, utilisée hors des tâches asynchrones.
#[cfg(any(feature = "share", test))]
#[derive(Debug)]
pub(crate) struct LogTail {
    path: PathBuf,
    /// Position lue jusqu'ici ; `None` avant la première lecture.
    offset: Option<u64>,
    /// Début de la dernière ligne, pas encore terminée.
    partial: Vec<u8>,
}

#[cfg(any(feature = "share", test))]
impl LogTail {
    pub(crate) fn new(path: PathBuf) -> Self {
        Self {
            path,
            offset: None,
            partial: Vec::new(),
        }
    }

    /// Lignes complètes ajoutées depuis la lecture précédente ; la première
    /// part de la fin du fichier. Un fichier raccourci (remis à zéro au
    /// lancement) est relu depuis le début. Appel bloquant.
    pub(crate) fn read_new(&mut self) -> std::io::Result<Vec<String>> {
        let mut file = File::open(&self.path)?;
        let len = file.metadata()?.len();
        let from = match self.offset {
            Some(offset) if offset <= len => offset,
            Some(_) | None => {
                self.partial.clear();
                0
            }
        };
        let start = from.max(len.saturating_sub(TAIL_BYTES));
        // Lecture qui ne part pas d'un début de ligne connu : la première
        // ligne, coupée, est écartée.
        let skip_first = start > 0 && (start != from || self.offset.is_none());
        if start != from {
            self.partial.clear();
        }
        file.seek(SeekFrom::Start(start))?;
        let mut bytes = std::mem::take(&mut self.partial);
        file.take(len - start).read_to_end(&mut bytes)?;
        self.offset = Some(len);
        Ok(self.split_lines(bytes, skip_first))
    }

    /// Lignes terminées de `bytes` ; la fin sans retour à la ligne est
    /// gardée pour la lecture suivante.
    fn split_lines(&mut self, bytes: Vec<u8>, skip_first: bool) -> Vec<String> {
        let mut pieces: Vec<&[u8]> = bytes.split(|byte| *byte == b'\n').collect();
        self.partial = pieces.pop().map(<[u8]>::to_vec).unwrap_or_default();
        let skip = usize::from(skip_first);
        pieces
            .into_iter()
            .skip(skip)
            .map(|line| {
                let line = line.strip_suffix(b"\r").unwrap_or(line);
                String::from_utf8_lossy(line).into_owned()
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write as _;

    use super::*;

    fn append(path: &Path, text: &str) {
        OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .unwrap()
            .write_all(text.as_bytes())
            .unwrap();
    }

    /// F64 : seules les lignes terminées sont rendues, une seule fois.
    #[test]
    fn tail_returns_each_finished_line_once() {
        let dir = tempfile::tempdir().unwrap();
        let path = log_file(dir.path());
        let mut tail = LogTail::new(path.clone());
        assert!(tail.read_new().is_err());
        append(&path, "un\ndeux\ntro");
        assert_eq!(tail.read_new().unwrap(), ["un", "deux"]);
        assert!(tail.read_new().unwrap().is_empty());
        append(&path, "is\r\nquatre\n");
        assert_eq!(tail.read_new().unwrap(), ["trois", "quatre"]);
        // Fichier remis à zéro : relu depuis le début.
        std::fs::write(&path, "neuf\n").unwrap();
        assert_eq!(tail.read_new().unwrap(), ["neuf"]);
    }

    /// F64 : un gros fichier n'est lu que par sa fin, sans ligne coupée.
    #[test]
    fn tail_of_a_big_file_starts_at_a_line() {
        let dir = tempfile::tempdir().unwrap();
        let path = log_file(dir.path());
        let line = "x".repeat(99);
        let count = usize::try_from(TAIL_BYTES).unwrap() / 100 * 3;
        append(&path, &format!("{line}\n").repeat(count));
        let lines = LogTail::new(path).read_new().unwrap();
        assert!(!lines.is_empty() && lines.len() < count);
        assert!(lines.iter().all(|read| *read == line));
    }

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
