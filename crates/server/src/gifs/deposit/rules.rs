//! Rules of the drop folder (F274), in pure logic: which files a sweep
//! looks at, what keeps one out for now or for good, the name a file takes
//! in the library, and the summary line of a sweep. No disk, no database.

use std::collections::{HashMap, HashSet};
use std::ffi::OsStr;
use std::path::{Component, Path, PathBuf};
use std::time::SystemTime;

use disvoice_protocol::{FileSize, GifLibraryState, GifName, StorageLimits};

use super::super::intake::{named, stem};
use super::super::rules::require_enabled;
use crate::files::{BlobHash, GIF_SIGNATURE_BYTES, LimitRefusal, check_library};

/// A regular file found in the folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Found {
    /// Path from the folder.
    pub(crate) relative: PathBuf,
    /// Size, in bytes.
    pub(crate) size: u64,
    /// Last modification, when the system tells it.
    pub(crate) modified: Option<SystemTime>,
}

/// What the sweeps know of the version of a file they saw.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Settled {
    /// Seen once: it is looked at by the next sweep if it has not changed
    /// meanwhile, so that a file being copied is not taken half-written.
    Waiting,
    /// In the library, or its content already known to it (removed by an
    /// admin included).
    Done,
    /// Not a GIF by its signature.
    NotAGif,
    /// Above the maximum size of a file, this one in bytes.
    TooLarge(u64),
    /// Could not be read.
    Unreadable,
    /// Kept out for now: library disabled or total quota reached.
    Blocked,
}

/// What a sweep read of a version of a file kept out for now: its
/// content, and the size of its thumbnail once drawn, so that it is
/// neither read nor decoded again while it and the room left do not
/// change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Known {
    /// Its content.
    pub(crate) content: BlobHash,
    /// Size of its thumbnail, once its first frame was decoded.
    pub(crate) thumbnail: Option<u64>,
}

impl Known {
    /// A content just read, its thumbnail not drawn yet.
    pub(crate) fn read(content: BlobHash) -> Self {
        Self {
            content,
            thumbnail: None,
        }
    }
}

/// A version of a file, and what is known of it: its content once read,
/// so that a file kept out for now is not read again while it is the same.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Seen {
    size: u64,
    modified: Option<SystemTime>,
    settled: Settled,
    known: Option<Known>,
}

/// A file to look at, with what a former sweep read of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Examined {
    /// The file.
    pub(crate) found: Found,
    /// What a former sweep read of this version.
    pub(crate) known: Option<Known>,
}

impl Seen {
    fn is_version_of(&self, found: &Found) -> bool {
        self.size == found.size && self.modified == found.modified
    }
}

/// What a sweep does with a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Verdict {
    /// New or changed: noted, looked at next time.
    Wait,
    /// Looked at now.
    Examine,
    /// Nothing to do.
    Skip,
}

/// Verdict on `found`, given what was seen of it and the current maximum
/// size of a file. A file kept out for good is looked at again only if it
/// changes, or, above the maximum size, if that maximum changes.
fn verdict(found: &Found, seen: Option<&Seen>, max_file: u64) -> Verdict {
    let Some(seen) = seen.filter(|seen| seen.is_version_of(found)) else {
        return Verdict::Wait;
    };
    match seen.settled {
        Settled::Waiting | Settled::Blocked => Verdict::Examine,
        Settled::TooLarge(max) if max != max_file => Verdict::Examine,
        Settled::Done | Settled::NotAGif | Settled::Unreadable | Settled::TooLarge(_) => {
            Verdict::Skip
        }
    }
}

/// What the sweeps remember of the files of the folder, for as long as the
/// server runs. The contents already imported are remembered by the
/// library itself, by hash: after a restart, each file is read once more.
#[derive(Debug, Default)]
pub(crate) struct Memory {
    seen: HashMap<PathBuf, Seen>,
}

impl Memory {
    /// The files of a sweep to look at now; files gone are forgotten, new or
    /// changed ones wait for the next sweep.
    pub(crate) fn plan(&mut self, found: Vec<Found>, max_file: u64) -> Vec<Examined> {
        let present: HashSet<&PathBuf> = found.iter().map(|file| &file.relative).collect();
        self.seen.retain(|path, _| present.contains(path));
        let mut examined = Vec::new();
        for file in found {
            let seen = self.seen.get(&file.relative);
            match verdict(&file, seen, max_file) {
                Verdict::Wait => self.settle(&file, Settled::Waiting, None),
                Verdict::Examine => {
                    let known = seen.and_then(|seen| seen.known.clone());
                    examined.push(Examined { found: file, known });
                }
                Verdict::Skip => {}
            }
        }
        examined
    }

    /// Notes what became of this version of a file, and what was read of
    /// it.
    pub(crate) fn settle(&mut self, found: &Found, settled: Settled, known: Option<Known>) {
        let seen = Seen {
            size: found.size,
            modified: found.modified,
            settled,
            known,
        };
        self.seen.insert(found.relative.clone(), seen);
    }
}

/// Why a file does not enter now; it enters once this changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Blocked {
    /// The library is disabled (F252).
    Disabled,
    /// The total quota would be exceeded (F259).
    QuotaFull,
}

/// Why a file does not enter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Refusal {
    /// For now.
    Blocked(Blocked),
    /// Above the maximum size of a file, this one in bytes.
    TooLarge(u64),
    /// Shorter than a GIF signature: not a GIF, without reading it.
    NotAGif,
}

/// Can a file of `size` bytes enter, by what is known before reading it:
/// the library enabled, at least a GIF signature, the maximum size of a
/// file (`files::check_library`, without the quota).
pub(crate) fn screen(
    (state, limits): (GifLibraryState, StorageLimits),
    size: u64,
) -> Result<(), Refusal> {
    let unbounded = StorageLimits {
        total_quota_bytes: None,
        ..limits
    };
    admissible((state, unbounded), 0, (size, 0))
}

/// Can a file of `size` bytes enter, with a thumbnail of `thumbnail`
/// bytes, under `state`, `limits` and `server` bytes already counted? The
/// library must be enabled, then the limits of an import apply
/// (`files::check_library`): maximum size, then total quota.
pub(crate) fn admissible(
    (state, limits): (GifLibraryState, StorageLimits),
    server: u64,
    (size, thumbnail): (u64, u64),
) -> Result<(), Refusal> {
    require_enabled(state).map_err(|_| Refusal::Blocked(Blocked::Disabled))?;
    if size < GIF_SIGNATURE_BYTES as u64 {
        return Err(Refusal::NotAGif);
    }
    let max = limits.max_file_bytes.get();
    let size = FileSize::new(size).map_err(|_| Refusal::TooLarge(max))?;
    check_library((size, thumbnail), limits, server).map_err(|refusal| match refusal {
        LimitRefusal::TooLarge(max) => Refusal::TooLarge(max.get()),
        // Never: an import is held to the maximum size of a file.
        LimitRefusal::AvatarTooLarge | LimitRefusal::BackgroundTooLarge => Refusal::TooLarge(max),
        LimitRefusal::Quota(_) => Refusal::Blocked(Blocked::QuotaFull),
        // Never: an import has no pending upload.
        LimitRefusal::TooManyUploads => Refusal::Blocked(Blocked::QuotaFull),
    })
}

/// Name in the library of the file at `relative`: its name without the
/// extension, preceded by its sub-folders (`memes/chat-qui-danse`), cut to
/// the length of a name. `None` never happens: the fallback name is valid.
pub(crate) fn library_name(relative: &Path) -> Option<GifName> {
    let parts: Vec<String> = relative
        .components()
        .filter_map(|component| match component {
            Component::Normal(part) => Some(part.to_string_lossy().into_owned()),
            Component::Prefix(_)
            | Component::RootDir
            | Component::CurDir
            | Component::ParentDir => None,
        })
        .collect();
    let Some((file, folders)) = parts.split_last() else {
        return named("");
    };
    let mut name = folders.join("/");
    if !name.is_empty() {
        name.push('/');
    }
    name.push_str(stem(file));
    named(&name)
}

/// Entries the sweeps leave out: hidden ones (`.DS_Store`, `.git`…).
pub(crate) fn is_hidden(name: &OsStr) -> bool {
    name.to_string_lossy().starts_with('.')
}

/// Files kept out for now by a sweep, for its summary line. While the
/// library is disabled, files are not read: those counted may include files
/// already in the library, so the line says "not looked at".
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Tally {
    disabled: usize,
    quota: usize,
}

impl Tally {
    /// Counts one more file kept out for `blocked`.
    pub(crate) fn add(&mut self, blocked: Blocked) {
        match blocked {
            Blocked::Disabled => self.disabled += 1,
            Blocked::QuotaFull => self.quota += 1,
        }
    }

    /// The one line a sweep logs, if it kept files out.
    pub(crate) fn line(&self) -> Option<String> {
        let reasons = [
            (
                self.disabled,
                "not looked at because the GIF library is disabled",
            ),
            (
                self.quota,
                "waiting because the total storage quota is reached",
            ),
        ];
        let parts: Vec<String> = reasons
            .iter()
            .filter(|(count, _)| *count > 0)
            .map(|(count, reason)| format!("{count} files {reason}"))
            .collect();
        (!parts.is_empty()).then(|| format!("GIF drop folder: {}", parts.join(", ")))
    }
}
