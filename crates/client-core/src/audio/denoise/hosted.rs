//! Reducer hosted on its own thread. DeepFilterNet is slow to
//! build (about 200 ms) and its state is not `Send` (libDF keeps
//! `Rc`s): it is therefore built, used and released on a thread of its own,
//! never on the processing thread.
//!
//! The processing thread asks for the reducer, checks at each block whether it
//! is ready (without waiting), then passes it each block and waits for its
//! response, at most [`REPLY_TIMEOUT`]: one round trip per 10 ms block,
//! through two short queues (no allocation per block). Forgetting what it
//! heard is asked without waiting: the reducer does it on its thread before
//! the next block. Returning the
//! reducer closes its queue: its thread stops and releases the model on its
//! side.
//!
//! Construction failed, thread stopped or response too slow: the
//! reducer is given up and the slot becomes "unavailable", with no
//! new attempt until the level is chosen again.

use std::sync::{Arc, mpsc};
use std::time::Duration;

use super::{Denoiser, push_out};
use crate::audio::{AudioError, BLOCK_SAMPLES, thread_priority};

/// Construction of a reducer, called on its thread.
pub(crate) type Build = Arc<dyn Fn() -> Result<Box<dyn Denoiser>, AudioError> + Send + Sync>;

/// Maximum wait for the reducer's response for a block: three blocks
/// (30 ms). DeepFilterNet returns a block in 0.2 ms (p99 under 1 ms on an M3);
/// a reducer that exceeds three blocks no longer keeps up with
/// real time anyway, and the processing thread, which also feeds the
/// speaker and reads the commands, must not wait for it any longer.
pub(crate) const REPLY_TIMEOUT: Duration = Duration::from_millis(30);

type Block = [f32; BLOCK_SAMPLES];

/// What the reducer thread is asked.
#[expect(
    clippy::large_enum_variant,
    reason = "a boxed block would be an allocation every 10 ms"
)]
enum Job {
    /// Denoise a block and hand it back.
    Denoise(Block),
    /// Forget everything heard so far (F447); no reply.
    Forget,
}

/// Jobs waiting at most: a [`Job::Forget`], then the block that follows it.
const PENDING_JOBS: usize = 2;

/// Outcome of the construction: the delay of the reducer, in samples.
type Built = mpsc::Receiver<Result<usize, AudioError>>;

/// Reducer absent, under construction, ready or given up.
pub(super) enum Slot {
    Empty,
    Loading {
        remote: Remote,
        built: Built,
    },
    Ready {
        remote: Remote,
        /// Delay the reducer adds to the signal, in samples at 48 kHz.
        delay: usize,
    },
    /// Construction failed or reducer given up: no new attempt
    /// before the next [`Slot::request`].
    Unavailable,
}

/// Processing-thread side of a hosted reducer.
pub(crate) struct Remote {
    jobs: mpsc::SyncSender<Job>,
    results: mpsc::Receiver<Block>,
    /// A [`Job::Forget`] was sent since the last block.
    forgetting: bool,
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
pub(crate) fn spawn(build: Build, timeout: Duration) -> std::io::Result<(Remote, Built)> {
    let (jobs, incoming) = mpsc::sync_channel::<Job>(PENDING_JOBS);
    let (outgoing, results) = mpsc::sync_channel::<Block>(1);
    let (done, built) = mpsc::sync_channel(1);
    std::thread::Builder::new()
        .name("disvoice-denoise".into())
        .spawn(move || host(build.as_ref(), &done, &incoming, &outgoing))?;
    let remote = Remote {
        jobs,
        results,
        forgetting: false,
        timeout,
    };
    Ok((remote, built))
}

impl Slot {
    /// Starts the construction if the reducer is neither ready nor in progress.
    pub(super) fn request(&mut self, build: &Build, timeout: Duration) {
        if matches!(self, Self::Loading { .. } | Self::Ready { .. }) {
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
            Ok(Ok(delay)) => {
                if let Self::Loading { remote, .. } = std::mem::replace(self, Self::Empty) {
                    *self = Self::Ready { remote, delay };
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

    pub(super) fn is_empty(&self) -> bool {
        matches!(self, Self::Empty)
    }

    pub(super) fn is_ready(&self) -> bool {
        matches!(self, Self::Ready { .. })
    }

    /// Delay of the ready reducer, in samples at 48 kHz.
    pub(super) fn delay(&self) -> usize {
        match self {
            Self::Ready { delay, .. } => *delay,
            Self::Empty | Self::Loading { .. } | Self::Unavailable => 0,
        }
    }

    pub(super) fn is_unavailable(&self) -> bool {
        matches!(self, Self::Unavailable)
    }

    /// Denoises a block through the ready reducer. Returns `false` if the block was not
    /// processed (it is then left as is): reducer not ready,
    /// or lost just now, in which case it is given up, without waiting for a
    /// late response that would be taken for the next block's.
    pub(super) fn denoise(&mut self, block: &mut Block) -> bool {
        let Self::Ready { remote, .. } = self else {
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

    /// Has the ready reducer forget what it heard, without waiting for it.
    pub(super) fn forget(&mut self) {
        let Self::Ready { remote, .. } = self else {
            return;
        };
        if let Err(lost) = remote.forget() {
            tracing::warn!("\"Advanced\" noise reduction given up: {lost}");
            *self = Self::Unavailable;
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
        self.send(Job::Denoise(*block))?;
        // The reducer may still be busy forgetting: a little more patience
        // for this block alone, rather than losing it for the whole call.
        let patience = if std::mem::take(&mut self.forgetting) {
            2 * self.timeout
        } else {
            self.timeout
        };
        match self.results.recv_timeout(patience) {
            Ok(denoised) => {
                *block = denoised;
                Ok(())
            }
            Err(mpsc::RecvTimeoutError::Timeout) => Err(Lost::TooSlow),
            Err(mpsc::RecvTimeoutError::Disconnected) => Err(Lost::Stopped),
        }
    }

    /// Has the reducer forget what it heard before the next block; asked
    /// twice in between, it does it once.
    fn forget(&mut self) -> Result<(), Lost> {
        if !self.forgetting {
            self.send(Job::Forget)?;
            self.forgetting = true;
        }
        Ok(())
    }

    fn send(&self, job: Job) -> Result<(), Lost> {
        self.jobs.try_send(job).map_err(|error| match error {
            // The queue is full only if a response was abandoned:
            // this side should not have been used again.
            mpsc::TrySendError::Full(_) => Lost::TooSlow,
            mpsc::TrySendError::Disconnected(_) => Lost::Stopped,
        })
    }
}

/// Reducer thread: construction, then one block returned for each block
/// received, until the queue closes.
fn host(
    build: &(dyn Fn() -> Result<Box<dyn Denoiser>, AudioError> + Send + Sync),
    done: &mpsc::SyncSender<Result<usize, AudioError>>,
    incoming: &mpsc::Receiver<Job>,
    outgoing: &mpsc::SyncSender<Block>,
) {
    let mut denoiser = match build() {
        Ok(denoiser) => denoiser,
        Err(error) => {
            let _ = done.send(Err(error));
            return;
        }
    };
    if done.send(Ok(denoiser.delay())).is_err() {
        return;
    }
    // The processing thread waits for each block: slower to get the processor,
    // this one would hold it back.
    thread_priority::raised(|| serve(denoiser.as_mut(), incoming, outgoing));
}

fn serve(
    denoiser: &mut dyn Denoiser,
    incoming: &mpsc::Receiver<Job>,
    outgoing: &mpsc::SyncSender<Block>,
) {
    while let Ok(job) = incoming.recv() {
        match job {
            Job::Denoise(mut block) => {
                denoiser.denoise(&mut block);
                if outgoing.send(block).is_err() {
                    return;
                }
            }
            Job::Forget => push_out(denoiser),
        }
    }
}
