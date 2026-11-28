//! Entrées/sorties du miroir : écriture atomique (fichier temporaire puis
//! renommage : personne ne lit un fichier tronqué), dernière version
//! synchronisée dans le dossier de données, fichier V1 mis de côté. Tout
//! est bloquant : à appeler par [`blocking`].

use std::ffi::OsString;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};

/// Nom de la dernière version synchronisée, dans le dossier de données.
pub(crate) const SYNCED_FILE: &str = "disvoice.synced.toml";

/// Suffixe du fichier V1 mis de côté.
const LEGACY_SUFFIX: &str = ".v1";

/// Exécute une entrée/sortie hors des tâches Tokio.
pub(crate) async fn blocking<R, F>(job: F) -> std::io::Result<R>
where
    R: Send + 'static,
    F: FnOnce() -> std::io::Result<R> + Send + 'static,
{
    tokio::task::spawn_blocking(job)
        .await
        .map_err(std::io::Error::other)?
}

/// Contenu d'un fichier, `None` s'il n'existe pas ; un octet hors UTF-8
/// devient « � », et l'analyse le signale à sa ligne.
pub(crate) fn read_optional(path: &Path) -> std::io::Result<Option<String>> {
    match std::fs::read(path) {
        Ok(bytes) => Ok(Some(String::from_utf8_lossy(&bytes).into_owned())),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

/// Remplace le contenu de `path` d'un seul coup.
pub(crate) fn write_atomic(path: &Path, text: &str) -> std::io::Result<()> {
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent)?;
    }
    let temporary = sibling(path, ".", ".tmp");
    let mut file = std::fs::File::create(&temporary)?;
    file.write_all(text.as_bytes())?;
    file.sync_all()?;
    drop(file);
    std::fs::rename(&temporary, path)
}

/// Écrit `text` si le disque montre encore `expected` : une édition en
/// cours, pas encore stable, n'est pas écrasée. Rend vrai si écrit.
pub(crate) fn replace_if(path: &Path, expected: &str, text: &str) -> std::io::Result<bool> {
    if read_optional(path)?.as_deref() != Some(expected) {
        return Ok(false);
    }
    write_atomic(path, text)?;
    Ok(true)
}

/// Copie le fichier V1 de côté (`disvoice.toml.v1`) ; rend le chemin de la
/// copie. L'original reste en place jusqu'à son remplacement atomique.
pub(crate) fn set_aside(path: &Path) -> std::io::Result<PathBuf> {
    let aside = sibling(path, "", LEGACY_SUFFIX);
    std::fs::copy(path, &aside)?;
    Ok(aside)
}

/// Chemin voisin : même dossier, nom entouré de `prefix` et `suffix`.
fn sibling(path: &Path, prefix: &str, suffix: &str) -> PathBuf {
    let mut name = OsString::from(prefix);
    name.push(path.file_name().unwrap_or(path.as_os_str()));
    name.push(suffix);
    path.with_file_name(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn atomic_write_replaces_without_leftovers() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("disvoice.toml");
        write_atomic(&path, "a").unwrap();
        write_atomic(&path, "b").unwrap();
        assert_eq!(read_optional(&path).unwrap().as_deref(), Some("b"));
        let names: Vec<_> = std::fs::read_dir(dir.path()).unwrap().collect();
        assert_eq!(names.len(), 1, "aucun fichier temporaire laissé");
    }

    #[test]
    fn an_edit_in_progress_is_not_overwritten() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("disvoice.toml");
        write_atomic(&path, "édité").unwrap();
        assert!(!replace_if(&path, "connu", "serveur").unwrap());
        assert_eq!(read_optional(&path).unwrap().as_deref(), Some("édité"));
        assert!(replace_if(&path, "édité", "serveur").unwrap());
        assert_eq!(read_optional(&path).unwrap().as_deref(), Some("serveur"));
    }

    #[test]
    fn legacy_file_is_set_aside() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("disvoice.toml");
        write_atomic(&path, "v1").unwrap();
        let aside = set_aside(&path).unwrap();
        assert_eq!(aside, dir.path().join("disvoice.toml.v1"));
        assert_eq!(read_optional(&path).unwrap().as_deref(), Some("v1"));
        assert_eq!(read_optional(&aside).unwrap().as_deref(), Some("v1"));
    }
}
