//! Mirror input/output: atomic write (temporary file then
//! rename: nobody reads a truncated file), last synchronized version
//! in the data folder, file of an older version set aside. Everything
//! is blocking: to be called through [`blocking`].

use std::ffi::OsString;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};

/// Name of the last synchronized version, in the data folder.
pub(crate) const SYNCED_FILE: &str = "disvoice.synced.toml";

/// Runs an input/output outside Tokio tasks.
pub(crate) async fn blocking<R, F>(job: F) -> std::io::Result<R>
where
    R: Send + 'static,
    F: FnOnce() -> std::io::Result<R> + Send + 'static,
{
    tokio::task::spawn_blocking(job)
        .await
        .map_err(std::io::Error::other)?
}

/// Content of a file, `None` if it does not exist; a non-UTF-8 byte
/// becomes "�", and the parsing reports it at its line.
pub(crate) fn read_optional(path: &Path) -> std::io::Result<Option<String>> {
    match std::fs::read(path) {
        Ok(bytes) => Ok(Some(String::from_utf8_lossy(&bytes).into_owned())),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

/// Replaces the content of `path` in one go.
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

/// Writes `text` if the disk still shows `expected`: an edit in
/// progress, not yet stable, is not overwritten. Returns true if written.
pub(crate) fn replace_if(path: &Path, expected: &str, text: &str) -> std::io::Result<bool> {
    if read_optional(path)?.as_deref() != Some(expected) {
        return Ok(false);
    }
    write_atomic(path, text)?;
    Ok(true)
}

/// Copies a file of an older version aside, named after it
/// (`disvoice.toml.v2`); returns the path of the copy. The original stays in
/// place until its atomic replacement.
pub(crate) fn set_aside(path: &Path, version: u32) -> std::io::Result<PathBuf> {
    let aside = sibling(path, "", &format!(".v{version}"));
    std::fs::copy(path, &aside)?;
    Ok(aside)
}

/// Neighboring path: same folder, name surrounded by `prefix` and `suffix`.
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
        assert_eq!(names.len(), 1, "no temporary file left");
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
        let aside = set_aside(&path, 1).unwrap();
        assert_eq!(aside, dir.path().join("disvoice.toml.v1"));
        assert_eq!(read_optional(&path).unwrap().as_deref(), Some("v1"));
        assert_eq!(read_optional(&aside).unwrap().as_deref(), Some("v1"));
    }
}
