//! Sounds of the pieces of music (F551): each is downloaded once, checked and
//! written to a file as it comes, read from that file by blocks, and removed
//! a while after its last reader.
//!
//! - `shelf`: what is kept and for how long, without files nor clock;
//! - `index`: where the frames are in a file, without files either;
//! - `download`: from the extractor to the file;
//! - `reading`: from the file to the connection.

use std::convert::Infallible;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use disvoice_protocol::VideoId;
use tokio::sync::{Notify, oneshot, watch};
use tokio::task::spawn_blocking;
use tokio::time::{Instant, sleep_until};

use crate::extractor::Extractor;

mod download;
mod file;
mod health;
mod index;
mod reading;
mod shelf;

pub use file::empty_folder;

pub(crate) use health::HealthWatch;
pub(crate) use reading::{Next, Reading};

use download::Download;
use file::{Disk, SystemDisk};
use reading::Piece;
use shelf::{Bounds, Leave, Shelf, SoundId};

/// Bounds of the sounds.
#[derive(Debug, Clone, Copy)]
pub struct SoundLimits {
    /// Most bytes on the disk, all sounds together (F551).
    pub total_bytes: u64,
    /// Most bytes downloaded for one piece. Six hours take 400 MB.
    pub piece_bytes: u64,
    /// Time a sound is kept once nobody uses it (F551).
    pub keep: Duration,
    /// Time a download goes on when the connection to the server is lost: it
    /// can be back within a minute (F549).
    pub linger: Duration,
}

impl Default for SoundLimits {
    fn default() -> Self {
        Self {
            total_bytes: 2_000_000_000,
            piece_bytes: 512 << 20,
            keep: Duration::from_secs(600),
            linger: Duration::from_secs(60),
        }
    }
}

/// What the shelf keeps with a sound.
struct Held {
    piece: Arc<Piece>,
    /// Dropped, it stops the download.
    _wanted: oneshot::Sender<Infallible>,
}

/// The sounds of this program, and the extractor they come from.
pub struct Sounds<E> {
    extractor: Arc<E>,
    disk: Arc<dyn Disk>,
    folder: PathBuf,
    limits: SoundLimits,
    shelf: Mutex<Shelf<Held>>,
    /// Something may have to go sooner than expected.
    changed: Notify,
    /// Did the last sound miss room?
    full: watch::Sender<bool>,
}

impl<E: Extractor> Sounds<E> {
    /// Empties `folder`, where only this program may write: a sound never
    /// outlives the program, so one cut short by a power cut is never taken
    /// for a whole one.
    pub fn new(extractor: Arc<E>, folder: &Path, limits: SoundLimits) -> io::Result<Self> {
        Self::on(Arc::new(SystemDisk), extractor, folder, limits)
    }

    fn on(
        disk: Arc<dyn Disk>,
        extractor: Arc<E>,
        folder: &Path,
        limits: SoundLimits,
    ) -> io::Result<Self> {
        empty_folder(folder)?;
        let bounds = Bounds {
            bytes: limits.total_bytes,
            keep: limits.keep,
            linger: limits.linger,
        };
        Ok(Self {
            extractor,
            disk,
            folder: folder.to_owned(),
            limits,
            shelf: Mutex::new(Shelf::new(bounds)),
            changed: Notify::new(),
            full: watch::Sender::new(false),
        })
    }

    /// Where the sounds come from.
    pub fn extractor(&self) -> &Arc<E> {
        &self.extractor
    }

    /// State of the program, room for the sounds included.
    pub(crate) fn health(&self) -> HealthWatch {
        HealthWatch::new(
            self.extractor.health(),
            self.extractor.refusal(),
            self.full.subscribe(),
        )
    }

    /// Prepares the sound of a video, or finds it: its download starts now,
    /// and goes on whether it is read or not.
    pub(crate) fn open(self: &Arc<Self>, video: &VideoId) -> Reading<E> {
        let mut shelf = self.shelf();
        if let Some((id, held)) = shelf.join(video) {
            let piece = Arc::clone(&held.piece);
            return Reading::new(Arc::clone(self), id, piece);
        }
        let piece = Arc::new(Piece::default());
        let (wanted, unwanted) = oneshot::channel();
        let id = shelf.add(
            video,
            Held {
                piece: Arc::clone(&piece),
                _wanted: wanted,
            },
        );
        // A download that ends takes the shelf.
        drop(shelf);
        let download = Download::new(Arc::clone(self), id, Arc::clone(&piece));
        tokio::spawn(download.run(video.clone(), unwanted));
        Reading::new(Arc::clone(self), id, piece)
    }

    /// Removes the sounds when their time comes, for ever.
    pub(crate) async fn tidy(&self) -> Infallible {
        loop {
            let next = self.shelf().next_deadline();
            let wait = async {
                match next {
                    Some(deadline) => sleep_until(deadline).await,
                    None => std::future::pending().await,
                }
            };
            tokio::select! {
                () = wait => {}
                () = self.changed.notified() => {}
            }
            let due = self.shelf().due(Instant::now());
            remove(due).await;
        }
    }

    /// One reader less.
    fn leave(&self, id: SoundId, leave: Leave) {
        self.shelf().leave(id, leave, Instant::now());
        self.changed.notify_one();
    }
}

impl<E> Sounds<E> {
    fn shelf(&self) -> MutexGuard<'_, Shelf<Held>> {
        self.shelf.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Tells the admin whether there is room (F546).
    fn say_full(&self, full: bool) {
        self.full
            .send_if_modified(|said| std::mem::replace(said, full) != full);
    }
}

/// Removes these sounds, files included: that can take a while.
async fn remove(sounds: Vec<Held>) {
    let file = |held: Held| held.piece.progress.borrow().file.clone();
    let files: Vec<_> = sounds.into_iter().filter_map(file).collect();
    if !files.is_empty() {
        // Only fails if the program is stopping.
        let _ = spawn_blocking(move || files.iter().for_each(|file| file.remove())).await;
    }
}

#[cfg(test)]
mod tests;
