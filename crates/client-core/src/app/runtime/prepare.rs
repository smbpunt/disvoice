//! Preparation of the files attached to the drafts (F239) and of the
//! chosen profile picture (F298), and import of a theme (F500), outside the engine task and outside the
//! async tasks: one file at a time, so that a single large image is ever
//! decoded at once. Each outcome comes back through
//! [`Preparations::next`], read by the engine loop.

use std::path::PathBuf;
use std::sync::Arc;

use tokio::sync::{Semaphore, mpsc};

use crate::app::model::attach::{PrepareFailure, PrepareRequest, PreparedFile};
use crate::app::themes::import::{ImportRefusal, PreparedTheme, read_theme};
use crate::files::attach::{Attachable, Loaded, load};
use crate::profile::{PhotoRefusal, PreparedPhoto, read_photo};

/// A profile picture prepared, or refused, for the ticket it was asked
/// with.
pub(super) type PhotoDone = (u64, Result<PreparedPhoto, PhotoRefusal>);

/// A theme prepared, or refused, for the ticket it was asked with.
pub(super) type ThemeDone = (u64, Result<PreparedTheme, ImportRefusal>);

/// A finished preparation.
pub(super) enum Prepared {
    /// A file attached to a draft, or imported into the GIF library.
    File(PreparedFile),
    /// The chosen profile picture.
    Photo(PhotoDone),
    /// The chosen theme.
    Theme(ThemeDone),
}

/// Preparations in progress.
pub(super) struct Preparations {
    done: mpsc::UnboundedSender<PreparedFile>,
    finished: mpsc::UnboundedReceiver<PreparedFile>,
    photo_done: mpsc::UnboundedSender<PhotoDone>,
    photos: mpsc::UnboundedReceiver<PhotoDone>,
    theme_done: mpsc::UnboundedSender<ThemeDone>,
    themes: mpsc::UnboundedReceiver<ThemeDone>,
    /// One preparation at a time.
    turn: Arc<Semaphore>,
}

impl Preparations {
    pub(super) fn new() -> Self {
        let (done, finished) = mpsc::unbounded_channel();
        let (photo_done, photos) = mpsc::unbounded_channel();
        let (theme_done, themes) = mpsc::unbounded_channel();
        Self {
            done,
            finished,
            photo_done,
            photos,
            theme_done,
            themes,
            turn: Arc::new(Semaphore::new(1)),
        }
    }

    /// Reads and prepares the file on a blocking thread, after the
    /// preparations asked before it.
    pub(super) fn start(&self, request: PrepareRequest) {
        let done = self.done.clone();
        let turn = Arc::clone(&self.turn);
        tokio::spawn(async move {
            let PrepareRequest {
                target,
                source,
                max,
            } = request;
            let outcome = prepare(turn, source, max.get()).await;
            if let Err(error) = &outcome {
                tracing::info!("attached file not prepared: {error}");
            }
            // Engine stopped: nobody left to take it.
            let _ = done.send(PreparedFile { target, outcome });
        });
    }

    /// Outcome of the next finished preparation.
    pub(super) async fn next(&mut self) -> Option<Prepared> {
        tokio::select! {
            Some(file) = self.finished.recv() => Some(Prepared::File(file)),
            Some(photo) = self.photos.recv() => Some(Prepared::Photo(photo)),
            Some(theme) = self.themes.recv() => Some(Prepared::Theme(theme)),
            else => None,
        }
    }

    /// Reads and prepares the chosen picture on a blocking thread, after
    /// the preparations asked before it; only its encoded bytes are kept.
    pub(super) fn start_photo(&self, ticket: u64, path: PathBuf) {
        let done = self.photo_done.clone();
        let turn = Arc::clone(&self.turn);
        tokio::spawn(async move {
            let outcome = in_turn(turn, move || read_photo(&path))
                .await
                .unwrap_or(Err(PhotoRefusal::Encoding));
            if let Err(refusal) = &outcome {
                tracing::info!("profile picture not prepared: {refusal}");
            }
            // Engine stopped: nobody left to take it.
            let _ = done.send((ticket, outcome));
        });
    }

    /// Reads and prepares the chosen theme and its image on a blocking
    /// thread, after the preparations asked before it.
    pub(super) fn start_theme(&self, ticket: u64, path: PathBuf) {
        let done = self.theme_done.clone();
        let turn = Arc::clone(&self.turn);
        tokio::spawn(async move {
            let outcome = in_turn(turn, move || read_theme(&path))
                .await
                .unwrap_or(Err(ImportRefusal::NotPrepared));
            if let Err(refusal) = &outcome {
                tracing::info!("theme not imported: {refusal}");
            }
            // Engine stopped: nobody left to take it.
            let _ = done.send((ticket, outcome));
        });
    }
}

/// Waits for its turn, then does `work` on a blocking thread; `None` if it is
/// interrupted.
async fn in_turn<T: Send + 'static>(
    turn: Arc<Semaphore>,
    work: impl FnOnce() -> T + Send + 'static,
) -> Option<T> {
    let permit = turn.acquire_owned().await.ok()?;
    let worked = tokio::task::spawn_blocking(move || {
        let done = work();
        drop(permit);
        done
    });
    worked.await.ok()
}

/// Waits for its turn, then loads the file on a blocking thread.
async fn prepare(
    turn: Arc<Semaphore>,
    source: Attachable,
    max: u64,
) -> Result<Loaded, PrepareFailure> {
    let permit = turn.acquire_owned().await?;
    let loaded = tokio::task::spawn_blocking(move || {
        let loaded = load(source, max);
        drop(permit);
        loaded
    })
    .await??;
    Ok(loaded)
}
