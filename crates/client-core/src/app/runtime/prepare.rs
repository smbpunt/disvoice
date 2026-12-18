//! Preparation of the files attached to the drafts (F239) and of the
//! chosen profile picture (F298), outside the engine task and outside the
//! async tasks: one file at a time, so that a single large image is ever
//! decoded at once. Each outcome comes back through
//! [`Preparations::next`], read by the engine loop.

use std::path::PathBuf;
use std::sync::Arc;

use tokio::sync::{Semaphore, mpsc};

use crate::app::model::attach::{PrepareFailure, PrepareRequest, PreparedFile};
use crate::files::attach::{Attachable, Loaded, load};
use crate::profile::{PhotoRefusal, PreparedPhoto, read_photo};

/// A profile picture prepared, or refused, for the ticket it was asked
/// with.
pub(super) type PhotoDone = (u64, Result<PreparedPhoto, PhotoRefusal>);

/// A finished preparation.
pub(super) enum Prepared {
    /// A file attached to a draft, or imported into the GIF library.
    File(PreparedFile),
    /// The chosen profile picture.
    Photo(PhotoDone),
}

/// Preparations in progress.
pub(super) struct Preparations {
    done: mpsc::UnboundedSender<PreparedFile>,
    finished: mpsc::UnboundedReceiver<PreparedFile>,
    photo_done: mpsc::UnboundedSender<PhotoDone>,
    photos: mpsc::UnboundedReceiver<PhotoDone>,
    /// One preparation at a time.
    turn: Arc<Semaphore>,
}

impl Preparations {
    pub(super) fn new() -> Self {
        let (done, finished) = mpsc::unbounded_channel();
        let (photo_done, photos) = mpsc::unbounded_channel();
        Self {
            done,
            finished,
            photo_done,
            photos,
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
            else => None,
        }
    }

    /// Reads and prepares the chosen picture on a blocking thread, after
    /// the preparations asked before it; only its encoded bytes are kept.
    pub(super) fn start_photo(&self, ticket: u64, path: PathBuf) {
        let done = self.photo_done.clone();
        let turn = Arc::clone(&self.turn);
        tokio::spawn(async move {
            let outcome = match turn.acquire_owned().await {
                Ok(permit) => tokio::task::spawn_blocking(move || {
                    let prepared = read_photo(&path);
                    drop(permit);
                    prepared
                })
                .await
                .unwrap_or(Err(PhotoRefusal::Encoding)),
                Err(_) => Err(PhotoRefusal::Encoding),
            };
            if let Err(refusal) = &outcome {
                tracing::info!("profile picture not prepared: {refusal}");
            }
            // Engine stopped: nobody left to take it.
            let _ = done.send((ticket, outcome));
        });
    }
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
