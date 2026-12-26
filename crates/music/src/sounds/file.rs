//! File of a sound: private, named after its video, removed with the last
//! one who uses it.

use std::fs::{self, DirBuilder, File, OpenOptions};
use std::io;
use std::os::unix::fs::{DirBuilderExt, FileExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use disvoice_protocol::VideoId;
use disvoice_protocol::companion::MusicFrame;
use tokio::runtime::Handle;

use super::index::{self, Span};
use super::shelf::SoundId;

/// What a sound asks of the disk; another one is full in the tests.
pub(super) trait Disk: Send + Sync {
    /// Makes an empty file, readable by its owner alone.
    fn create(&self, path: &Path) -> io::Result<File>;
    /// Writes all these bytes at this place.
    fn write(&self, file: &File, bytes: &[u8], at: u64) -> io::Result<()>;
}

/// The real one.
pub(super) struct SystemDisk;

impl Disk for SystemDisk {
    fn create(&self, path: &Path) -> io::Result<File> {
        OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(path)
    }

    fn write(&self, file: &File, bytes: &[u8], at: u64) -> io::Result<()> {
        file.write_all_at(bytes, at)
    }
}

/// Room a new sound needs at least, in bytes: also that of the small files of
/// `yt-dlp`, on the same disk.
pub(super) const LEAST_ROOM: usize = 1 << 20;

/// Does this error mean that there is no room left?
pub(super) fn is_full(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded
    )
}

/// Makes an empty private folder, without anything a previous run of the
/// program left there.
pub fn empty_folder(path: &Path) -> io::Result<()> {
    match fs::remove_dir_all(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
        Ok(()) | Err(_) => {}
    }
    DirBuilder::new().recursive(true).mode(0o700).create(path)
}

/// File being written or read. Removed when its sound goes, or at the latest
/// when it is dropped: whatever happens, a sound nobody holds any more leaves
/// nothing.
pub(super) struct SoundFile {
    disk: Arc<dyn Disk>,
    file: File,
    path: PathBuf,
    removed: AtomicBool,
}

impl SoundFile {
    /// Makes the file of a video. The number makes the name unique: a new
    /// download never meets the file of the previous one. Fails if the disk
    /// is about to be full. Blocks.
    pub(super) fn create(
        disk: &Arc<dyn Disk>,
        folder: &Path,
        video: &VideoId,
        id: SoundId,
    ) -> io::Result<Self> {
        let path = folder.join(format!("{video}.{}", id.0));
        let made = Self {
            disk: Arc::clone(disk),
            file: disk.create(&path)?,
            path,
            removed: AtomicBool::new(false),
        };
        let room = made.write(&vec![0; LEAST_ROOM], 0);
        if let Err(error) = room.and_then(|()| made.file.set_len(0)) {
            // Now: the name can serve again at once.
            made.remove();
            return Err(error);
        }
        Ok(made)
    }

    /// Removes the file, for good; what is open can still be read. Blocks.
    pub(super) fn remove(&self) {
        if !self.removed.swap(true, Ordering::Relaxed) {
            unlink(&self.path);
        }
    }

    /// Writes these bytes at this place. Blocks.
    pub(super) fn write(&self, bytes: &[u8], at: u64) -> io::Result<()> {
        self.disk.write(&self.file, bytes, at)
    }

    /// Reads the frames of `span`, checked again. Blocks.
    pub(super) fn read(&self, span: Span) -> io::Result<Vec<MusicFrame>> {
        let mut bytes = vec![0; span.length];
        self.file.read_exact_at(&mut bytes, span.start)?;
        index::decode(&bytes, span).ok_or_else(|| io::ErrorKind::InvalidData.into())
    }
}

impl Drop for SoundFile {
    fn drop(&mut self) {
        if self.removed.load(Ordering::Relaxed) {
            return;
        }
        // Rare: a download stopped while its file was being made.
        let path = std::mem::take(&mut self.path);
        match Handle::try_current() {
            Ok(runtime) => drop(runtime.spawn_blocking(move || unlink(&path))),
            Err(_) => unlink(&path),
        }
    }
}

fn unlink(path: &Path) {
    if let Err(error) = fs::remove_file(path) {
        tracing::warn!("file of a sound not removed: {}", error.kind());
    }
}
