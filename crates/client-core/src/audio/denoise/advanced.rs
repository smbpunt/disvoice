//! The "Advanced" reducer as the stage sees it: asked for, built, primed,
//! then given each block, and given up when it can no longer serve (F126).
//!
//! The reducer runs elsewhere ([`Host`]). A block it does not hand back within
//! [`REPLY_PATIENCE`] is late: the stage does without it, and its answer is
//! thrown away when it arrives. Until then nothing more is sent nor awaited,
//! so that a stall costs the processing thread one wait, not one per block.
//! The blocks skipped meanwhile are missing from what the reducer heard: it is
//! primed again before it takes over.
//!
//! Lates that pile up ([`Lateness`]), a failed construction or a stopped
//! thread end it. The cause is kept, and nothing is tried again before the
//! next [`Advanced::request`].

use std::sync::Arc;
use std::time::Duration;

use super::lateness::{LATE_LIMIT, LATE_WINDOW, Lateness, REPLY_PATIENCE};
use super::{Block, NoiseStatus};
use crate::audio::AudioError;
use crate::audio::clock::{Clock, SystemClock};

/// Blocks a reducer must have heard in a row before it takes over: the 30 ms
/// it delays the signal by.
pub(super) const WARMUP_BLOCKS: usize = 3;

/// What the reducer is asked.
#[expect(
    clippy::large_enum_variant,
    reason = "a boxed block would be an allocation every 10 ms"
)]
pub(crate) enum Job {
    /// Denoise a block and hand it back.
    Denoise(Block),
    /// Forget everything heard so far (F447); no reply.
    Forget,
}

/// Where the "Advanced" reducers run.
pub(crate) trait Host {
    /// Starts building a reducer, without waiting for it.
    fn start(&self) -> Result<Box<dyn Hosted + Send>, Cause>;
}

/// A reducer that runs elsewhere, one block at a time.
pub(crate) trait Hosted {
    /// Once the construction is over: its outcome, with the delay the reducer
    /// adds to the signal, in samples at 48 kHz. Never blocks.
    fn built(&mut self) -> Option<Result<usize, Cause>>;

    /// Hands it a job, without waiting. The previous block must be back.
    fn send(&mut self, job: Job) -> Result<(), Cause>;

    /// The block sent last, denoised; `None` if it is not ready after
    /// `patience`.
    fn answer(&mut self, patience: Duration) -> Result<Option<Block>, Cause>;
}

/// Why "Advanced" cannot serve.
#[derive(Debug, thiserror::Error)]
pub(crate) enum Cause {
    #[error("thread not created: {0}")]
    Thread(#[source] std::io::Error),
    #[error("construction failed: {0}")]
    Build(#[source] AudioError),
    /// Error of libDF on a block.
    #[error("reducer failed: {0}")]
    Failed(String),
    /// Panic of libDF, during the construction or later.
    #[error("reducer thread stopped by a panic: {0}")]
    Crashed(String),
    #[error("reducer thread stopped")]
    Stopped,
    #[error(
        "no response within the delay ({} ms), {LATE_LIMIT} times in {} s: machine too slow",
        REPLY_PATIENCE.as_millis(),
        LATE_WINDOW.as_secs()
    )]
    TooSlow,
}

impl Cause {
    /// What the interface says of it.
    fn status(&self) -> NoiseStatus {
        match self {
            Self::TooSlow => NoiseStatus::AdvancedTooSlow,
            Self::Thread(_)
            | Self::Build(_)
            | Self::Failed(_)
            | Self::Crashed(_)
            | Self::Stopped => NoiseStatus::AdvancedFailed,
        }
    }
}

/// Reducer absent, under construction, ready or given up.
enum Slot {
    Empty,
    Loading(Box<dyn Hosted + Send>),
    Ready(Ready),
    Unavailable(Cause),
}

/// A reducer that can serve.
struct Ready {
    hosted: Box<dyn Hosted + Send>,
    /// Delay it adds to the signal, in samples at 48 kHz.
    delay: usize,
    /// The answer to a late block has not come yet.
    owed: bool,
    /// Blocks heard in a row, up to [`WARMUP_BLOCKS`].
    heard: usize,
    /// A [`Job::Forget`] was sent since the last block.
    forgetting: bool,
}

/// Outcome of a block handed to a reducer.
#[expect(
    clippy::large_enum_variant,
    reason = "a boxed block would be an allocation every 10 ms"
)]
enum Reply {
    InTime(Block),
    Late,
    /// Late, but it was still busy forgetting.
    Forgetting,
}

/// "Advanced" reducer: at most one at a time, built on request.
pub(crate) struct Advanced {
    host: Box<dyn Host + Send>,
    clock: Arc<dyn Clock>,
    /// Maximum wait for an answer: [`REPLY_PATIENCE`], longer in the tests
    /// where a loaded machine must not make a block late.
    patience: Duration,
    slot: Slot,
    lateness: Lateness,
}

impl Advanced {
    pub(crate) fn new(host: Box<dyn Host + Send>, patience: Duration) -> Self {
        Self::on_clock(host, patience, Arc::new(SystemClock::new()))
    }

    /// Same, the lates being dated by `clock`.
    pub(crate) fn on_clock(
        host: Box<dyn Host + Send>,
        patience: Duration,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            host,
            clock,
            patience,
            slot: Slot::Empty,
            lateness: Lateness::default(),
        }
    }

    /// Starts building a reducer, unless one is ready or being built. The
    /// lates of the previous one are not held against it.
    pub(super) fn request(&mut self) {
        match self.slot {
            Slot::Loading(_) | Slot::Ready(_) => {}
            Slot::Empty | Slot::Unavailable(_) => {
                self.lateness = Lateness::default();
                match self.host.start() {
                    Ok(hosted) => self.slot = Slot::Loading(hosted),
                    Err(cause) => self.give_up(cause),
                }
            }
        }
    }

    /// Follows the construction, never blocking.
    pub(super) fn poll(&mut self) {
        let Slot::Loading(hosted) = &mut self.slot else {
            return;
        };
        match hosted.built() {
            None => {}
            Some(Err(cause)) => self.give_up(cause),
            Some(Ok(delay)) => {
                if let Slot::Loading(hosted) = std::mem::replace(&mut self.slot, Slot::Empty) {
                    self.slot = Slot::Ready(Ready {
                        hosted,
                        delay,
                        owed: false,
                        heard: 0,
                        forgetting: false,
                    });
                }
            }
        }
    }

    /// Built and not given up.
    pub(super) fn is_ready(&self) -> bool {
        matches!(self.slot, Slot::Ready(_))
    }

    /// Ready, and what it would hand back now is real signal.
    pub(super) fn is_primed(&self) -> bool {
        matches!(&self.slot, Slot::Ready(ready) if ready.heard >= WARMUP_BLOCKS)
    }

    /// Delay of the ready reducer, in samples at 48 kHz.
    pub(super) fn delay(&self) -> usize {
        match &self.slot {
            Slot::Ready(ready) => ready.delay,
            Slot::Empty | Slot::Loading(_) | Slot::Unavailable(_) => 0,
        }
    }

    /// State for the interface.
    pub(super) fn status(&self) -> NoiseStatus {
        match &self.slot {
            Slot::Unavailable(cause) => cause.status(),
            Slot::Empty | Slot::Loading(_) | Slot::Ready(_) => NoiseStatus::AsChosen,
        }
    }

    /// Why it was given up.
    pub(super) fn cause(&self) -> Option<&Cause> {
        match &self.slot {
            Slot::Unavailable(cause) => Some(cause),
            Slot::Empty | Slot::Loading(_) | Slot::Ready(_) => None,
        }
    }

    /// The block denoised by the ready reducer; `None` if it does not hand it
    /// back in time, in which case it may just have been given up.
    pub(super) fn denoise(&mut self, block: &Block) -> Option<Block> {
        let Slot::Ready(ready) = &mut self.slot else {
            return None;
        };
        match ready.denoise(block, self.patience) {
            Ok(Reply::InTime(denoised)) => return Some(denoised),
            Ok(Reply::Forgetting) => self.lateness.excuse(self.clock.now()),
            Ok(Reply::Late) => {
                if self.lateness.late(self.clock.now()) {
                    self.give_up(Cause::TooSlow);
                }
            }
            Err(cause) => self.give_up(cause),
        }
        None
    }

    /// Has the ready reducer forget what it heard, without waiting for it.
    pub(super) fn forget(&mut self) {
        if let Slot::Ready(ready) = &mut self.slot
            && let Err(cause) = ready.forget()
        {
            self.give_up(cause);
        }
    }

    /// Returns the reducer, built or not: the next one starts afresh.
    pub(super) fn release(&mut self) {
        self.slot = Slot::Empty;
    }

    fn give_up(&mut self, cause: Cause) {
        tracing::warn!("\"Advanced\" noise reduction unavailable: {cause}");
        self.slot = Slot::Unavailable(cause);
    }
}

impl Ready {
    /// Round trip with the reducer, at most `patience` long.
    fn denoise(&mut self, block: &Block, patience: Duration) -> Result<Reply, Cause> {
        if self.owed {
            if self.hosted.answer(Duration::ZERO)?.is_none() {
                self.heard = 0;
                return Ok(Reply::Late);
            }
            // Of a block already played without it.
            self.owed = false;
        }
        self.hosted.send(Job::Denoise(*block))?;
        self.heard = (self.heard + 1).min(WARMUP_BLOCKS);
        let forgetting = std::mem::take(&mut self.forgetting);
        match self.hosted.answer(patience)? {
            Some(denoised) => Ok(Reply::InTime(denoised)),
            None => {
                self.owed = true;
                Ok(if forgetting {
                    Reply::Forgetting
                } else {
                    Reply::Late
                })
            }
        }
    }

    /// Asked twice before the next block, it does it once.
    fn forget(&mut self) -> Result<(), Cause> {
        if !self.forgetting {
            self.hosted.send(Job::Forget)?;
            self.forgetting = true;
        }
        Ok(())
    }
}
