//! Preparation of the files attached to the drafts (F239), outside the
//! engine task and outside the async tasks: one file at a time, so that
//! a single large image is ever decoded at once. Each outcome comes back
//! through [`Preparations::next`], read by the engine loop.

use std::sync::Arc;

use tokio::sync::{Semaphore, mpsc};

use crate::app::model::attach::{PrepareFailure, PrepareRequest, PreparedFile};
use crate::files::attach::{Attachable, Loaded, load};

/// Preparations in progress.
pub(super) struct Preparations {
    done: mpsc::UnboundedSender<PreparedFile>,
    finished: mpsc::UnboundedReceiver<PreparedFile>,
    /// One preparation at a time.
    turn: Arc<Semaphore>,
}

impl Preparations {
    pub(super) fn new() -> Self {
        let (done, finished) = mpsc::unbounded_channel();
        Self {
            done,
            finished,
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
                place,
                id,
                source,
                max,
            } = request;
            let outcome = prepare(turn, source, max.get()).await;
            if let Err(error) = &outcome {
                tracing::info!("attached file not prepared: {error}");
            }
            // Engine stopped: nobody left to take it.
            let _ = done.send(PreparedFile { place, id, outcome });
        });
    }

    /// Outcome of the next finished preparation.
    pub(super) async fn next(&mut self) -> Option<PreparedFile> {
        self.finished.recv().await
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
