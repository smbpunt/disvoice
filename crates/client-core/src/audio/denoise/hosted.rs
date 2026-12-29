//! Reducer hosted on its own thread. DeepFilterNet is slow to
//! build (about 200 ms) and its state is not `Send` (libDF keeps
//! `Rc`s): it is therefore built, used and released on a thread of its own,
//! never on the processing thread.
//!
//! One round trip per 10 ms block, through two short queues (no allocation
//! per block). Forgetting what it heard is asked without waiting: the reducer
//! does it on its thread before the next block. Dropping this side closes its
//! queue: its thread stops and releases the model on its side.
//!
//! How long to wait, and when to give the reducer up, is decided in
//! [`super::advanced`]. A panic of libDF is caught to keep its message: an
//! application without a console would lose it.

use std::any::Any;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

use super::advanced::{Cause, Host, Hosted, Job};
use super::{Block, Denoiser, push_out};
use crate::audio::AudioError;

/// Construction of a reducer, called on its thread.
pub(crate) type Build = Arc<dyn Fn() -> Result<Box<dyn Denoiser>, AudioError> + Send + Sync>;

/// Jobs waiting at most, when the thread is stalled: a [`Job::Forget`], the
/// block that follows it, then another [`Job::Forget`].
const PENDING_JOBS: usize = 3;

/// Pause between two looks at the answer.
const ANSWER_POLL: Duration = Duration::from_micros(500);

/// Starts each reducer on a thread of its own.
pub(crate) struct ThreadHost(pub(crate) Build);

/// Processing-thread side of a hosted reducer.
struct Remote {
    jobs: mpsc::SyncSender<Job>,
    /// Outcome of the construction: the delay of the reducer, in samples.
    built: mpsc::Receiver<Result<usize, Cause>>,
    results: mpsc::Receiver<Result<Block, Cause>>,
}

impl Host for ThreadHost {
    fn start(&self) -> Result<Box<dyn Hosted + Send>, Cause> {
        let build = Arc::clone(&self.0);
        let (jobs, incoming) = mpsc::sync_channel::<Job>(PENDING_JOBS);
        let (outgoing, results) = mpsc::sync_channel(1);
        let (done, built) = mpsc::sync_channel(1);
        std::thread::Builder::new()
            .name("disvoice-denoise".into())
            .spawn(move || host(&build, &done, &incoming, &outgoing))
            .map_err(Cause::Thread)?;
        Ok(Box::new(Remote {
            jobs,
            built,
            results,
        }))
    }
}

impl Hosted for Remote {
    fn built(&mut self) -> Option<Result<usize, Cause>> {
        match self.built.try_recv() {
            Ok(built) => Some(built),
            Err(mpsc::TryRecvError::Disconnected) => Some(Err(Cause::Stopped)),
            Err(mpsc::TryRecvError::Empty) => None,
        }
    }

    fn send(&mut self, job: Job) -> Result<(), Cause> {
        // Never full: a block is sent only once the previous one is back.
        self.jobs
            .try_send(job)
            .map_err(|_| match self.results.try_recv() {
                // It stopped while forgetting: it said why.
                Ok(Err(cause)) => cause,
                Ok(Ok(_)) | Err(_) => Cause::Stopped,
            })
    }

    fn answer(&mut self, patience: Duration) -> Result<Option<Block>, Cause> {
        // Not `recv_timeout`: under Windows, it ends on a tick of the system
        // timer, up to 15 ms late. `sleep` is precise there.
        let start = Instant::now();
        loop {
            match self.results.try_recv() {
                Ok(result) => return result.map(Some),
                Err(mpsc::TryRecvError::Disconnected) => return Err(Cause::Stopped),
                Err(mpsc::TryRecvError::Empty) => {}
            }
            let left = patience.saturating_sub(start.elapsed());
            if left.is_zero() {
                return Ok(None);
            }
            std::thread::sleep(ANSWER_POLL.min(left));
        }
    }
}

/// Reducer thread: construction, then the jobs until the queue closes.
fn host(
    build: &Build,
    done: &mpsc::SyncSender<Result<usize, Cause>>,
    incoming: &mpsc::Receiver<Job>,
    outgoing: &mpsc::SyncSender<Result<Block, Cause>>,
) {
    let built = catch_unwind(AssertUnwindSafe(|| build()))
        .map_err(|panic| Cause::Crashed(message(panic.as_ref())))
        .and_then(|built| built.map_err(Cause::Build));
    let mut denoiser = match built {
        Ok(denoiser) => denoiser,
        Err(cause) => {
            let _ = done.send(Err(cause));
            return;
        }
    };
    if done.send(Ok(denoiser.delay())).is_err() {
        return;
    }
    let served = catch_unwind(AssertUnwindSafe(|| {
        serve(denoiser.as_mut(), incoming, outgoing);
    }));
    if let Err(panic) = served {
        let _ = outgoing.send(Err(Cause::Crashed(message(panic.as_ref()))));
    }
}

/// One block returned for each block received, until it no longer works.
fn serve(
    denoiser: &mut dyn Denoiser,
    incoming: &mpsc::Receiver<Job>,
    outgoing: &mpsc::SyncSender<Result<Block, Cause>>,
) {
    while let Ok(job) = incoming.recv() {
        match job {
            Job::Denoise(mut block) => {
                denoiser.denoise(&mut block);
                let failure = denoiser.failure().map(|why| Cause::Failed(why.to_owned()));
                let failed = failure.is_some();
                if outgoing.send(failure.map_or(Ok(block), Err)).is_err() || failed {
                    return;
                }
            }
            Job::Forget => push_out(denoiser),
        }
    }
}

/// What a panic said.
fn message(panic: &(dyn Any + Send)) -> String {
    panic
        .downcast_ref::<&str>()
        .map(|text| (*text).to_owned())
        .or_else(|| panic.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "unknown panic".to_owned())
}
