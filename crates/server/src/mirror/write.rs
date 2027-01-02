//! Mirror input/output: atomic write (temporary file then
//! rename: nobody reads a truncated file), last synchronized version
//! in the data folder, file of an older version set aside. Everything
//! is blocking: to be called through [`blocking`].

use std::ffi::OsString;
use std::fs::File;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};

use super::access::Access;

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

/// New content of the configuration file, whole on the disk beside it: only the
/// renaming is left. The writing takes long, a slow disk being waited for; the
/// file is therefore checked after it, not before.
struct Replacement<'a> {
    /// The configuration file.
    path: &'a Path,
    /// The same, or the file that it is a link to.
    target: PathBuf,
    access: Access,
    prepared: Prepared,
}

impl<'a> Replacement<'a> {
    /// The file will keep its access, and a link will still lead to it.
    fn prepare(path: &'a Path, text: &str) -> std::io::Result<Self> {
        let link = link_target(path)?;
        if link.is_none() {
            create_folder(path)?;
        }
        let target = link.unwrap_or_else(|| path.to_path_buf());
        let told = |error| through_link(path, &target, error);
        let access = Access::of(&target).map_err(told)?;
        let prepared = Prepared::new(&target, text.as_bytes(), access).map_err(told)?;
        Ok(Self {
            path,
            target,
            access,
            prepared,
        })
    }

    /// Puts it in place if the disk still shows `expected`, with the same
    /// access; returns true if done. What an admin does between this last look
    /// and the renaming that follows it at once is all that can be lost.
    fn install_over(self, expected: Option<&str>) -> std::io::Result<bool> {
        if !shows(self.path, expected)? || Access::of(&self.target)? != self.access {
            return Ok(false);
        }
        self.prepared
            .install(&self.target)
            .map_err(|error| through_link(self.path, &self.target, error))?;
        if self.access.is_lost_by_owner(&self.target) {
            tracing::warn!(
                "{} now belongs to the user that runs the server, which could not leave it to \
                 its owner; its permissions are the same. To read it again, its owner must join \
                 its group, or take it back (chown)",
                self.target.display()
            );
        }
        Ok(true)
    }
}

/// The same error, that says where the link `path` leads, if it is one.
fn through_link(path: &Path, target: &Path, error: std::io::Error) -> std::io::Error {
    if path == target {
        return error;
    }
    let reason = format!("it is a link to {}: {error}", target.display());
    std::io::Error::new(error.kind(), reason)
}

/// Replaces the content of a file of the server, `path`, with that of
/// `original`: it is never open to more people, even when it already says
/// `text`. A link is replaced like a file.
pub(crate) fn write_copy(path: &Path, text: &str, original: &Path) -> std::io::Result<()> {
    let same = read_optional(path)?.as_deref() == Some(text);
    let access = Access::of(path)?.at_most(original);
    // Another user may own it: a new file is then needed.
    if same && access.tighten(path) {
        return Ok(());
    }
    create_folder(path)?;
    Prepared::new(path, text.as_bytes(), access)?.install(path)
}

/// Creates the folder of `path`.
fn create_folder(path: &Path) -> std::io::Result<()> {
    match path.parent().filter(|p| !p.as_os_str().is_empty()) {
        Some(parent) => std::fs::create_dir_all(parent),
        None => Ok(()),
    }
}

/// The file at the end of the links, `None` if `path` is not one.
#[cfg(unix)]
fn link_target(path: &Path) -> std::io::Result<Option<PathBuf>> {
    if !std::fs::symlink_metadata(path).is_ok_and(|file| file.is_symlink()) {
        return Ok(None);
    }
    std::fs::canonicalize(path).map(Some).map_err(|error| {
        let reason = match error.kind() {
            ErrorKind::NotFound => "it is a link to a file that does not exist".to_owned(),
            _ => format!("it is a link that leads to no file: {error}"),
        };
        std::io::Error::new(error.kind(), reason)
    })
}

/// A link is replaced like a file.
#[cfg(not(unix))]
fn link_target(_: &Path) -> std::io::Result<Option<PathBuf>> {
    Ok(None)
}

/// Whole file under a temporary name, which does not outlive it.
struct Prepared {
    temporary: PathBuf,
}

impl Prepared {
    /// Writes this content beside `path`.
    fn new(path: &Path, content: &[u8], access: Access) -> std::io::Result<Self> {
        let prepared = Self {
            temporary: sibling(path, ".", ".tmp"),
        };
        let mut file = create(&prepared.temporary, access)?;
        access.give(&file, &prepared.temporary)?;
        file.write_all(content)?;
        file.sync_all()?;
        Ok(prepared)
    }

    /// Puts it at `path`, in one go.
    fn install(self, path: &Path) -> std::io::Result<()> {
        std::fs::rename(&self.temporary, path)
    }
}

impl Drop for Prepared {
    fn drop(&mut self) {
        // Once installed, there is nothing left to remove; otherwise, the next
        // writing removes what stays.
        let _ = std::fs::remove_file(&self.temporary);
    }
}

/// Creates the file. One that a server stopped on the way left there is not
/// used again: it may be open to more people.
fn create(path: &Path, access: Access) -> std::io::Result<File> {
    let mut options = access.options();
    options.write(true).create_new(true);
    match options.open(path) {
        Err(error) if error.kind() == ErrorKind::AlreadyExists => {
            std::fs::remove_file(path)?;
            options.open(path)
        }
        created => created,
    }
}

/// Does the disk show this content (`None`: no file)?
fn shows(path: &Path, expected: Option<&str>) -> std::io::Result<bool> {
    Ok(read_optional(path)?.as_deref() == expected)
}

/// Writes `text` if the disk still shows `expected` (`None`: no file): an edit
/// in progress, not yet stable, is not overwritten. Returns true if written. A
/// read-only file is refused, though its folder would let it be replaced: it is
/// its admin who wants it so.
pub(crate) fn replace_if(path: &Path, expected: Option<&str>, text: &str) -> std::io::Result<bool> {
    if !shows(path, expected)? {
        return Ok(false);
    }
    if expected.is_some() && std::fs::metadata(path)?.permissions().readonly() {
        let error = "the file is read-only";
        return Err(std::io::Error::new(ErrorKind::PermissionDenied, error));
    }
    Replacement::prepare(path, text)?.install_over(expected)
}

/// Copies a file of an older version aside, named after it
/// (`disvoice.toml.v2`), with the same access; returns the path of the copy. The
/// original stays in place until its atomic replacement.
pub(crate) fn set_aside(path: &Path, version: u32) -> std::io::Result<PathBuf> {
    let aside = sibling(path, "", &format!(".v{version}"));
    Prepared::new(&aside, &std::fs::read(path)?, Access::of(path)?)?.install(&aside)?;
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

    /// Writes `text` over whatever is there.
    fn write_atomic(path: &Path, text: &str) -> std::io::Result<()> {
        let current = read_optional(path)?;
        assert!(Replacement::prepare(path, text)?.install_over(current.as_deref())?);
        Ok(())
    }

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
        assert!(!replace_if(&path, Some("connu"), "serveur").unwrap());
        assert_eq!(read_optional(&path).unwrap().as_deref(), Some("édité"));
        assert!(replace_if(&path, Some("édité"), "serveur").unwrap());
        assert_eq!(read_optional(&path).unwrap().as_deref(), Some("serveur"));
    }

    /// The admin saves the file while the server waits for the disk to have
    /// its own version: theirs stays, whether their editor writes in the file or
    /// replaces it.
    #[test]
    fn an_edit_made_while_the_server_writes_is_not_overwritten() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("disvoice.toml");
        let in_place = || std::fs::write(&path, "admin").unwrap();
        let replaced = || {
            let new = dir.path().join("new");
            std::fs::write(&new, "admin").unwrap();
            std::fs::rename(&new, &path).unwrap();
        };
        let edits: [&dyn Fn(); 2] = [&in_place, &replaced];
        for edit in edits {
            std::fs::write(&path, "connu").unwrap();
            let replacement = Replacement::prepare(&path, "serveur").unwrap();
            edit();
            assert!(!replacement.install_over(Some("connu")).unwrap());
            assert_eq!(read_optional(&path).unwrap().as_deref(), Some("admin"));
            let names: Vec<_> = std::fs::read_dir(dir.path()).unwrap().collect();
            assert_eq!(names.len(), 1, "no temporary file left");
        }
    }

    /// The same, for an admin who closes the file to the others.
    #[cfg(unix)]
    #[test]
    fn a_file_closed_while_the_server_writes_is_not_opened_again() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("disvoice.toml");
        let mode = |mode| std::fs::set_permissions(&path, PermissionsExt::from_mode(mode)).unwrap();
        std::fs::write(&path, "connu").unwrap();
        mode(0o644);
        let replacement = Replacement::prepare(&path, "serveur").unwrap();
        mode(0o600);
        assert!(!replacement.install_over(Some("connu")).unwrap());
        assert!(replace_if(&path, Some("connu"), "serveur").unwrap());
        let file = std::fs::metadata(&path).unwrap();
        assert_eq!(file.permissions().mode() & 0o777, 0o600);
    }

    #[test]
    fn a_file_that_appeared_meanwhile_is_not_overwritten() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("disvoice.toml");
        assert!(replace_if(&path, None, "serveur").unwrap());
        assert!(!replace_if(&path, None, "autre").unwrap());
        assert_eq!(read_optional(&path).unwrap().as_deref(), Some("serveur"));
    }

    /// The replacement fails once the temporary file is written, as for a file
    /// mounted alone in a container.
    #[test]
    fn a_failed_replacement_leaves_nothing_behind() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("disvoice.toml");
        std::fs::create_dir_all(path.join("occupied")).unwrap();
        assert!(write_atomic(&path, "a").is_err());
        let names: Vec<_> = std::fs::read_dir(dir.path()).unwrap().collect();
        assert_eq!(names.len(), 1, "no temporary file left");
    }

    /// Whoever runs the test, root included.
    #[test]
    fn a_read_only_file_is_left_as_it_is() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("disvoice.toml");
        write_atomic(&path, "admin").unwrap();
        let writable = std::fs::metadata(&path).unwrap().permissions();
        let mut read_only = writable.clone();
        read_only.set_readonly(true);
        std::fs::set_permissions(&path, read_only).unwrap();
        let error = replace_if(&path, Some("admin"), "serveur").unwrap_err();
        assert_eq!(error.kind(), ErrorKind::PermissionDenied);
        assert_eq!(read_optional(&path).unwrap().as_deref(), Some("admin"));
        std::fs::set_permissions(&path, writable).unwrap();
        assert!(replace_if(&path, Some("admin"), "serveur").unwrap());
    }

    /// What a server stopped on the way left, open to all, is not filled with the
    /// content of a reserved file.
    #[cfg(unix)]
    #[test]
    fn a_leftover_temporary_file_is_not_used_again() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("disvoice.toml");
        write_atomic(&path, "a").unwrap();
        std::fs::set_permissions(&path, PermissionsExt::from_mode(0o600)).unwrap();
        let temporary = dir.path().join(".disvoice.toml.tmp");
        std::fs::write(&temporary, "").unwrap();
        let mut opened = File::open(&temporary).unwrap();
        write_atomic(&path, "secret").unwrap();
        assert_eq!(read_optional(&path).unwrap().as_deref(), Some("secret"));
        assert_eq!(std::io::read_to_string(&mut opened).unwrap(), "");
    }

    /// The last synchronized version is the server's own: a broken link in its
    /// place does not stop it.
    #[cfg(unix)]
    #[test]
    fn a_broken_link_in_place_of_a_copy_is_replaced() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(SYNCED_FILE);
        std::os::unix::fs::symlink("gone", &path).unwrap();
        write_copy(&path, "a", &dir.path().join("disvoice.toml")).unwrap();
        assert!(!path.is_symlink());
        assert_eq!(read_optional(&path).unwrap().as_deref(), Some("a"));
    }

    /// As any file that the server creates.
    #[cfg(unix)]
    #[test]
    fn a_new_file_has_the_usual_permissions() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let (path, usual) = (dir.path().join("disvoice.toml"), dir.path().join("usual"));
        write_atomic(&path, "a").unwrap();
        File::create(&usual).unwrap();
        let mode = |path: &Path| std::fs::metadata(path).unwrap().permissions().mode();
        assert_eq!(mode(&path), mode(&usual));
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
