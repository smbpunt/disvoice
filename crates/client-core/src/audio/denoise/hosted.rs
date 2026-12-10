//! Reducer hosted on its own thread. DeepFilterNet is slow to
//! build (about 200 ms) and its state is not `Send` (libDF keeps
//! `Rc`s): it is therefore built, used and released on a thread of its own,
//! never on the processing thread.
//!
//! The processing thread asks for the reducer, checks at each block whether it
//! is ready (without waiting), then passes it each block and waits for its
//! response, at most [`REPLY_TIMEOUT`]: one round trip per 10 ms block,
//! through two one-slot queues (no allocation per block). Returning the
//! reducer closes its queue: its thread stops and releases the model on its
//! side.
//!
//! Construction failed, thread stopped or response too slow: the
//! reducer is given up and the slot becomes "unavailable", with no
//! new attempt until the level is chosen again.

use std::sync::{Arc, mpsc};
use std::time::Duration;

use super::Denoiser;
use crate::audio::{AudioError, BLOCK_SAMPLES};

/// Construction of a reducer, called on its thread.
pub(crate) type Build = Arc<dyn Fn() -> Result<Box<dyn Denoiser>, AudioError> + Send + Sync>;

/// Maximum wait for the reducer's response for a block: three blocks
/// (30 ms). DeepFilterNet returns a block in 0.2 ms (p99 under 1 ms on an M3);
/// a reducer that exceeds three blocks no longer keeps up with
/// real time anyway, and the processing thread, which also feeds the
/// speaker and reads the commands, must not wait for it any longer.
pub(crate) const REPLY_TIMEOUT: Duration = Duration::from_millis(30);

type Block = [f32; BLOCK_SAMPLES];

/// Reducer absent, under construction, ready or given up.
pub(super) enum Slot {
    Empty,
    Loading {
        remote: Remote,
        built: mpsc::Receiver<Result<(), AudioError>>,
    },
    Ready(Remote),
    /// Construction failed or reducer given up: no new attempt
    /// before the next [`Slot::request`].
    Unavailable,
}

/// Processing-thread side of a hosted reducer.
pub(crate) struct Remote {
    blocks: mpsc::SyncSender<Block>,
    results: mpsc::Receiver<Block>,
    /// Maximum wait for a response: [`REPLY_TIMEOUT`] (longer in
    /// tests where the reducer must always answer, so that a loaded
    /// CI machine does not make it give up).
    timeout: Duration,
}

/// The hosted reducer no longer responds.
#[derive(Debug, thiserror::Error)]
pub(crate) enum Lost {
    /// No response within the delay: reducer too slow or frozen.
    #[error("no response within the delay (machine too slow?)")]
    TooSlow,
    /// The reducer thread has stopped (libDF panic).
    #[error("reducer thread stopped")]
    Stopped,
}

/// Starts a reducer thread; returns its side (responses awaited at
/// most `timeout`) and the queue that will say whether construction succeeded.
pub(crate) fn spawn(
    build: Build,
    timeout: Duration,
) -> std::io::Result<(Remote, mpsc::Receiver<Result<(), AudioError>>)> {
    let (blocks, incoming) = mpsc::sync_channel::<Block>(1);
    let (outgoing, results) = mpsc::sync_channel::<Block>(1);
    let (done, built) = mpsc::sync_channel(1);
    std::thread::Builder::new()
        .name("disvoice-denoise".into())
        .spawn(move || host(build.as_ref(), &done, &incoming, &outgoing))?;
    let remote = Remote {
        blocks,
        results,
        timeout,
    };
    Ok((remote, built))
}

impl Slot {
    /// Starts the construction if the reducer is neither ready nor in progress.
    pub(super) fn request(&mut self, build: &Build, timeout: Duration) {
        if matches!(self, Self::Loading { .. } | Self::Ready(_)) {
            return;
        }
        match spawn(Arc::clone(build), timeout) {
            Ok((remote, built)) => *self = Self::Loading { remote, built },
            Err(error) => {
                tracing::warn!("\"Advanced\" noise reduction: thread not created: {error}");
                *self = Self::Unavailable;
            }
        }
    }

    /// Follows the construction, never blocking; a failure is logged
    /// and makes the slot unavailable.
    pub(super) fn poll(&mut self) {
        let Self::Loading { built, .. } = self else {
            return;
        };
        match built.try_recv() {
            Ok(Ok(())) => {
                if let Self::Loading { remote, .. } = std::mem::replace(self, Self::Empty) {
                    *self = Self::Ready(remote);
                }
            }
            Ok(Err(error)) => {
                tracing::warn!("\"Advanced\" noise reduction unavailable: {error}");
                *self = Self::Unavailable;
            }
            Err(mpsc::TryRecvError::Disconnected) => {
                tracing::warn!("\"Advanced\" noise reduction: construction interrupted");
                *self = Self::Unavailable;
            }
            Err(mpsc::TryRecvError::Empty) => {}
        }
    }

    pub(super) fn is_ready(&self) -> bool {
        matches!(self, Self::Ready(_))
    }

    pub(super) fn is_unavailable(&self) -> bool {
        matches!(self, Self::Unavailable)
    }

    /// Denoises a block through the ready reducer. Returns `false` if the block was not
    /// processed (it is then left as is): reducer not ready,
    /// or lost just now, in which case it is given up, without waiting for a
    /// late response that would be taken for the next block's.
    pub(super) fn denoise(&mut self, block: &mut Block) -> bool {
        let Self::Ready(remote) = self else {
            return false;
        };
        match remote.denoise(block) {
            Ok(()) => true,
            Err(lost) => {
                tracing::warn!("\"Advanced\" noise reduction given up: {lost}");
                *self = Self::Unavailable;
                false
            }
        }
    }

    /// Returns the reducer (or gives up its construction): the next
    /// [`Self::request`] will build a new one, with its state reset.
    pub(super) fn release(&mut self) {
        *self = Self::Empty;
    }
}

impl Remote {
    /// Round trip with the reducer thread, bounded by its delay. On
    /// error, the block is not modified and this side does not need to be
    /// used again.
    pub(crate) fn denoise(&mut self, block: &mut Block) -> Result<(), Lost> {
        if let Err(error) = self.blocks.try_send(*block) {
            return Err(match error {
                // The queue is full only if a response was abandoned:
                // this side should not have been used again.
                mpsc::TrySendError::Full(_) => Lost::TooSlow,
                mpsc::TrySendError::Disconnected(_) => Lost::Stopped,
            });
        }
        match self.results.recv_timeout(self.timeout) {
            Ok(denoised) => {
                *block = denoised;
                Ok(())
            }
            Err(mpsc::RecvTimeoutError::Timeout) => Err(Lost::TooSlow),
            Err(mpsc::RecvTimeoutError::Disconnected) => Err(Lost::Stopped),
        }
    }
}

/// Reducer thread: construction, then one block returned for each block
/// received, until the queue closes.
fn host(
    build: &(dyn Fn() -> Result<Box<dyn Denoiser>, AudioError> + Send + Sync),
    done: &mpsc::SyncSender<Result<(), AudioError>>,
    incoming: &mpsc::Receiver<Block>,
    outgoing: &mpsc::SyncSender<Block>,
) {
    let mut denoiser = match build() {
        Ok(denoiser) => denoiser,
        Err(error) => {
            let _ = done.send(Err(error));
            return;
        }
    };
    if done.send(Ok(())).is_err() {
        return;
    }
    while let Ok(mut block) = incoming.recv() {
        denoiser.denoise(&mut block);
        if outgoing.send(block).is_err() {
            return;
        }
    }
}
