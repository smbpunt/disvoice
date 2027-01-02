//! Who may read and write the files of the mirror: a file written again keeps
//! its permissions, its owner and its group, and a copy of its content is not
//! open to more people. Unix only: elsewhere, a new file takes what its folder
//! gives.

#[cfg(not(unix))]
pub(super) use elsewhere::Access;
#[cfg(unix)]
pub(super) use unix::Access;

#[cfg(unix)]
mod unix {
    use std::fs::{File, Metadata, OpenOptions, Permissions};
    use std::io::{ErrorKind, Result};
    use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt, fchown};
    use std::path::Path;

    /// What the server needs on a file that it owns.
    const OWN: u32 = 0o600;

    /// Access to give to a file.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub(in crate::mirror) enum Access {
        /// A new file, without the permissions that are not among these.
        New(u32),
        /// As the file that it replaces.
        Kept { owner: u32, group: u32, mode: u32 },
    }

    impl Access {
        /// The one of the file at `path`, of a new file if there is none.
        pub(in crate::mirror) fn of(path: &Path) -> Result<Self> {
            Ok(existing(path)?.map_or(Self::New(0o666), |file| Self::Kept {
                owner: file.uid(),
                group: file.gid(),
                mode: file.mode() & 0o777,
            }))
        }

        /// The same, closed to whoever could not read `original`, if it exists.
        pub(in crate::mirror) fn at_most(self, original: &Path) -> Self {
            let allowed = match existing(original) {
                Ok(None) => return self,
                // Nothing says that both files have the same group.
                Ok(Some(original)) => OWN | without_group(original.mode()),
                // Nothing is known of it: to the server alone.
                Err(_) => OWN,
            };
            match self {
                Self::New(mode) => Self::New(mode & allowed),
                Self::Kept { owner, group, mode } => Self::Kept {
                    owner,
                    group,
                    mode: mode & allowed,
                },
            }
        }

        /// How to create the file: closed to the others until [`Self::give`].
        pub(in crate::mirror) fn options(self) -> OpenOptions {
            let mut options = OpenOptions::new();
            options.mode(match self {
                Self::New(mode) => mode,
                Self::Kept { .. } => OWN,
            });
            options
        }

        /// Gives it to `file`, just created at `path` and still empty. What the
        /// system refuses is left out, and the server can always read the file.
        pub(in crate::mirror) fn give(self, file: &File, path: &Path) -> Result<()> {
            let Self::Kept { owner, group, mode } = self else {
                return Ok(());
            };
            let own = file.metadata()?.uid();
            if fchown(file, Some(owner), Some(group)).is_ok()
                && file.set_permissions(Permissions::from_mode(mode)).is_ok()
                && File::open(path).is_ok()
            {
                return Ok(());
            }
            if file.metadata()?.uid() != own {
                fchown(file, Some(own), None)?;
            }
            let mode = if fchown(file, None, Some(group)).is_ok() {
                mode
            } else {
                without_group(mode)
            };
            // Some file systems have no permissions: as it was created, then.
            let _ = file.set_permissions(Permissions::from_mode(mode | OWN));
            Ok(())
        }

        /// Takes from the file at `path` the permissions that it has beyond
        /// these; false if it still has them.
        pub(in crate::mirror) fn tighten(self, path: &Path) -> bool {
            let Self::Kept { mode, .. } = self else {
                return true;
            };
            let wider = |file: Metadata| file.mode() & 0o777 & !mode != 0;
            !std::fs::metadata(path).is_ok_and(wider)
                || std::fs::set_permissions(path, Permissions::from_mode(mode)).is_ok()
        }

        /// Did the owner of the file lose it, now that it is replaced at `path`,
        /// without being able to read it like anyone?
        pub(in crate::mirror) fn is_lost_by_owner(self, path: &Path) -> bool {
            let Self::Kept { owner, mode, .. } = self else {
                return false;
            };
            mode & 0o004 == 0 && std::fs::metadata(path).is_ok_and(|file| file.uid() != owner)
        }
    }

    fn existing(path: &Path) -> Result<Option<Metadata>> {
        match std::fs::metadata(path) {
            Ok(file) => Ok(Some(file)),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error),
        }
    }

    /// `mode` for a file of another group, which may no more than the others.
    fn without_group(mode: u32) -> u32 {
        mode & (0o707 | (mode & 0o007) << 3)
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        fn given(access: Access) -> (tempfile::TempDir, Metadata) {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("file");
            let file = access.options().write(true).create_new(true).open(&path);
            let file = file.unwrap();
            if matches!(access, Access::Kept { .. }) {
                assert_eq!(file.metadata().unwrap().mode() & 0o777, 0o600);
            }
            access.give(&file, &path).unwrap();
            File::open(&path).expect("the server reads its file");
            let given = file.metadata().unwrap();
            (dir, given)
        }

        /// Another account, that only root can give a file to.
        const OTHER: u32 = 54_321;

        #[test]
        fn the_others_have_what_they_had_when_the_group_changes() {
            for (mode, expected) in [(0o640, 0o600), (0o664, 0o644), (0o604, 0o604)] {
                assert_eq!(without_group(mode), expected, "{mode:o}");
            }
        }

        /// The server read the file through its group: once its owner, it needs
        /// the permissions of an owner.
        #[test]
        fn a_file_whose_owner_cannot_be_kept_stays_readable_by_the_server() {
            let (_dir, own) = given(Access::New(0o666));
            let (_dir, file) = given(Access::Kept {
                owner: OTHER,
                group: own.gid(),
                mode: 0o060,
            });
            if file.uid() != OTHER {
                assert_eq!(file.mode() & 0o777, 0o660);
            }
        }

        #[test]
        fn a_group_that_cannot_be_kept_opens_the_file_to_no_other() {
            let (_dir, own) = given(Access::New(0o666));
            let (_dir, file) = given(Access::Kept {
                owner: own.uid(),
                group: OTHER,
                mode: 0o640,
            });
            if file.gid() != OTHER {
                assert_eq!(file.mode() & 0o777, 0o600);
            }
        }

        #[test]
        fn an_owner_who_can_no_longer_read_the_file_is_noticed() {
            let (dir, own) = given(Access::New(0o666));
            let path = dir.path().join("file");
            let lost = |owner, mode| {
                let group = own.gid();
                Access::Kept { owner, group, mode }.is_lost_by_owner(&path)
            };
            assert!(lost(OTHER, 0o640));
            assert!(!lost(OTHER, 0o644));
            assert!(!lost(own.uid(), 0o640));
        }

        /// A loop of links: nobody knows who may read the original.
        #[test]
        fn a_copy_of_a_file_that_cannot_be_seen_is_for_the_server_alone() {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("loop");
            std::os::unix::fs::symlink("loop", &path).unwrap();
            let (_dir, file) = given(Access::New(0o666).at_most(&path));
            assert_eq!(file.mode() & 0o777, 0o600);
        }

        /// Needs a user in two groups, or root.
        #[test]
        fn the_group_is_kept() {
            let (_dir, own) = given(Access::New(0o666));
            let groups = std::process::Command::new("id").arg("-G").output().unwrap();
            let groups = String::from_utf8(groups.stdout).unwrap();
            let groups = groups.split_whitespace().map(|id| id.parse().unwrap());
            let Some(group) = groups.into_iter().find(|group| *group != own.gid()) else {
                eprintln!("skipped: this user has a single group");
                return;
            };
            let (_dir, file) = given(Access::Kept {
                owner: own.uid(),
                group,
                mode: 0o640,
            });
            assert_eq!((file.gid(), file.mode() & 0o777), (group, 0o640));
        }
    }
}

#[cfg(not(unix))]
mod elsewhere {
    use std::fs::{File, OpenOptions};
    use std::io::Result;
    use std::path::Path;

    /// Nothing to keep nor to give.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub(in crate::mirror) struct Access;

    impl Access {
        pub(in crate::mirror) fn of(_: &Path) -> Result<Self> {
            Ok(Self)
        }

        pub(in crate::mirror) fn at_most(self, _: &Path) -> Self {
            self
        }

        pub(in crate::mirror) fn options(self) -> OpenOptions {
            OpenOptions::new()
        }

        pub(in crate::mirror) fn give(self, _: &File, _: &Path) -> Result<()> {
            Ok(())
        }

        pub(in crate::mirror) fn tighten(self, _: &Path) -> bool {
            true
        }

        pub(in crate::mirror) fn is_lost_by_owner(self, _: &Path) -> bool {
            false
        }
    }
}
