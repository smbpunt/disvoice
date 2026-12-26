//! Versions of `yt-dlp` kept on the disk: the one in service and the previous
//! one, each in its folder. A single small file names them. A folder it does
//! not name is never used: whenever the program is stopped, a version is in
//! service whole or not at all.

use std::fs::{self, DirBuilder, File};
use std::io;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};

use super::archive::remove;
use super::version::ReleaseVersion;
use crate::key::write_private;

/// File that names the versions kept, the one in service first, one a line.
const NAMES: &str = "in-service";

/// Version being prepared: its archive, then its folder.
const NEW_ARCHIVE: &str = "new.zip";
const NEW: &str = "new";

/// Versions kept.
const KEPT: usize = 2;

/// The folder of the versions.
#[derive(Clone)]
pub(super) struct Versions {
    folder: PathBuf,
    /// Name of the executable in the folder of a version.
    executable: String,
    /// The one in service first.
    kept: Vec<ReleaseVersion>,
}

impl Versions {
    /// Opens the folder, made private at the first start, and removes what no
    /// longer has its place there. Blocks.
    pub(super) fn open(folder: &Path, executable: String) -> io::Result<Self> {
        DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(folder)?;
        let names = match fs::read_to_string(folder.join(NAMES)) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => String::new(),
            // Not a text: what it named is lost, and downloaded again.
            Err(error) if error.kind() == io::ErrorKind::InvalidData => String::new(),
            names => names?,
        };
        let kept = names.lines().filter_map(|line| line.parse().ok());
        let versions = Self {
            folder: folder.to_owned(),
            executable,
            kept: kept.take(KEPT).collect(),
        };
        if let Err(error) = versions.sweep() {
            // It takes room, and is never used.
            tracing::warn!("folder of yt-dlp not cleaned: {error}");
        }
        Ok(versions)
    }

    /// Versions kept, the one in service first.
    pub(super) fn kept(&self) -> &[ReleaseVersion] {
        &self.kept
    }

    /// Executable of a version kept.
    pub(super) fn executable(&self, version: &ReleaseVersion) -> PathBuf {
        self.folder.join(version.as_str()).join(&self.executable)
    }

    /// Where to put the archive of a new version.
    pub(super) fn new_archive(&self) -> PathBuf {
        self.folder.join(NEW_ARCHIVE)
    }

    /// Folder where to unpack it.
    pub(super) fn new_folder(&self) -> PathBuf {
        self.folder.join(NEW)
    }

    /// Executable of the new version, once unpacked.
    pub(super) fn new_executable(&self) -> PathBuf {
        self.new_folder().join(&self.executable)
    }

    /// Names the new version, in service from the next start on, then
    /// `previous`. The others go with the next [`Self::sweep`]. Blocks.
    pub(super) fn keep_new(
        &mut self,
        version: ReleaseVersion,
        previous: Option<ReleaseVersion>,
    ) -> io::Result<()> {
        let folder = self.folder.join(version.as_str());
        // Kept but unusable, or it would not be installed again.
        remove(&folder)?;
        fs::rename(self.new_folder(), &folder)?;
        File::open(&self.folder)?.sync_all()?;
        let kept: Vec<_> = [version].into_iter().chain(previous).collect();
        let names: Vec<_> = kept.iter().map(ReleaseVersion::as_str).collect();
        write_private(&self.folder, &self.folder.join(NAMES), &names.join("\n"))?;
        self.kept = kept;
        Ok(())
    }

    /// Removes everything but the versions kept. Blocks.
    pub(super) fn sweep(&self) -> io::Result<()> {
        for entry in fs::read_dir(&self.folder)? {
            let entry = entry?;
            let name = entry.file_name();
            let kept = self.kept.iter().any(|version| name == *version.as_str());
            if name != *NAMES && !kept {
                remove(&entry.path())?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXECUTABLE: &str = "yt-dlp";

    fn version(day: u32) -> ReleaseVersion {
        format!("2026.12.{day:02}.000000").parse().unwrap()
    }

    fn names(folder: &Path) -> Vec<String> {
        let entries = fs::read_dir(folder).unwrap();
        let mut names: Vec<_> = entries
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    fn prepare(versions: &Versions, content: &str) {
        fs::create_dir(versions.new_folder()).unwrap();
        fs::write(versions.new_executable(), content).unwrap();
        fs::write(versions.new_archive(), "archive").unwrap();
    }

    fn open(folder: &Path) -> Versions {
        Versions::open(folder, EXECUTABLE.into()).unwrap()
    }

    /// F550: the version in service and the previous one, never more.
    #[test]
    fn two_versions_are_kept_and_found_again() {
        let folder = tempfile::tempdir().unwrap();
        let folder = folder.path();
        let mut versions = open(folder);
        assert_eq!(versions.kept(), []);
        let mut previous = None;
        for day in 1..=3 {
            prepare(&versions, &day.to_string());
            versions.keep_new(version(day), previous).unwrap();
            versions.sweep().unwrap();
            previous = Some(version(day));
        }
        let expected = ["2026.12.02.000000", "2026.12.03.000000", NAMES];
        assert_eq!(names(folder), expected);
        let versions = open(folder);
        assert_eq!(versions.kept(), [version(3), version(2)]);
        for day in [2, 3] {
            let content = fs::read_to_string(versions.executable(&version(day)));
            assert_eq!(content.unwrap(), day.to_string());
        }
    }

    /// F550: stopped at any moment, the program finds the previous version at
    /// its next start, and nothing of the other one.
    #[test]
    fn a_version_half_installed_is_never_in_service() {
        let folder = tempfile::tempdir().unwrap();
        let folder = folder.path();
        let mut versions = open(folder);
        prepare(&versions, "old");
        versions.keep_new(version(1), None).unwrap();
        // Before its folder has its name, then before it is named.
        prepare(&versions, "half");
        fs::create_dir(folder.join(version(2).as_str())).unwrap();
        fs::write(folder.join("in-service.new"), version(2).as_str()).unwrap();
        let versions = open(folder);
        assert_eq!(versions.kept(), [version(1)]);
        assert_eq!(names(folder), ["2026.12.01.000000", NAMES]);
    }

    /// Damaged but still named, a version is replaced by a whole one.
    #[test]
    fn a_version_can_be_installed_again() {
        let folder = tempfile::tempdir().unwrap();
        let mut versions = open(folder.path());
        for content in ["damaged", "whole"] {
            prepare(&versions, content);
            versions.keep_new(version(1), None).unwrap();
        }
        let content = fs::read_to_string(versions.executable(&version(1)));
        assert_eq!(content.unwrap(), "whole");
    }

    #[test]
    fn unreadable_names_keep_nothing() {
        let folder = tempfile::tempdir().unwrap();
        for names in [&b"../../etc\n"[..], b"\xff\xfe"] {
            fs::write(folder.path().join(NAMES), names).unwrap();
            assert_eq!(open(folder.path()).kept(), []);
        }
    }
}
