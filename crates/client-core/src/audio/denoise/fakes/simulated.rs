//! "Advanced" reducer without a thread, on a manual clock: each block takes
//! the time the test decides, and waiting for it moves the clock.

use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use super::Denoiser;
use crate::audio::clock::{Clock as _, ManualClock};
use crate::audio::denoise::REPLY_PATIENCE;
use crate::audio::denoise::advanced::{Advanced, Cause, Host, Hosted, Job};
use crate::audio::denoise::{Block, push_out};

/// Builds a denoiser of the simulated machine.
type Make = fn() -> Box<dyn Denoiser + Send>;

/// Called while an answer is awaited, the clock having moved.
type Meanwhile = Box<dyn FnMut() + Send>;

/// Test side of the simulated machine; its copies drive the same one.
#[derive(Clone)]
pub(crate) struct Simulated {
    state: Arc<Mutex<State>>,
    clock: ManualClock,
    make: Make,
    meanwhile: Arc<Mutex<Option<Meanwhile>>>,
}

struct State {
    /// Time taken by a block.
    cost: Duration,
    /// Time taken to forget.
    forget_cost: Duration,
    builds: usize,
    broken_model: bool,
    dead: bool,
    waited: Duration,
}

impl Simulated {
    /// Machine that answers at once.
    pub(crate) fn new(clock: ManualClock, make: Make) -> Self {
        let state = State {
            cost: Duration::ZERO,
            forget_cost: Duration::ZERO,
            builds: 0,
            broken_model: false,
            dead: false,
            waited: Duration::ZERO,
        };
        Self {
            state: Arc::new(Mutex::new(state)),
            clock,
            make,
            meanwhile: Arc::default(),
        }
    }

    /// Calls `meanwhile` at each wait for an answer.
    pub(crate) fn while_awaited(&self, meanwhile: impl FnMut() + Send + 'static) {
        *self.meanwhile.lock().expect("simulated machine") = Some(Box::new(meanwhile));
    }

    /// The product's "Advanced", patience included, on this machine.
    pub(crate) fn advanced(&self) -> Advanced {
        let clock = Arc::new(self.clock.clone());
        Advanced::on_clock(Box::new(self.clone()), REPLY_PATIENCE, clock)
    }

    /// From now on, a block takes `cost`.
    pub(crate) fn takes(&self, cost: Duration) {
        self.state().cost = cost;
    }

    /// From now on, forgetting takes `cost`.
    pub(crate) fn forgets_in(&self, cost: Duration) {
        self.state().forget_cost = cost;
    }

    /// The next constructions fail, or not.
    pub(crate) fn breaks_the_model(&self, broken: bool) {
        self.state().broken_model = broken;
    }

    /// The thread of the current reducer is dead; the next one is not.
    pub(crate) fn kill(&self) {
        self.state().dead = true;
    }

    /// Constructions started so far.
    pub(crate) fn builds(&self) -> usize {
        self.state().builds
    }

    /// Total time spent waiting for answers.
    pub(crate) fn waited(&self) -> Duration {
        self.state().waited
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().expect("simulated machine")
    }
}

impl Host for Simulated {
    fn start(&self) -> Result<Box<dyn Hosted + Send>, Cause> {
        let mut state = self.state();
        state.builds += 1;
        state.dead = false;
        Ok(Box::new(Reducer {
            machine: self.clone(),
            denoiser: (self.make)(),
            busy_until: Duration::ZERO,
            answer: None,
        }))
    }
}

/// One reducer of the machine.
struct Reducer {
    machine: Simulated,
    denoiser: Box<dyn Denoiser + Send>,
    busy_until: Duration,
    /// The block in progress, and when it is ready.
    answer: Option<(Duration, Block)>,
}

impl Reducer {
    /// Works for `cost` once the current job is done; when it is over.
    fn work(&mut self, cost: Duration) -> Duration {
        self.busy_until = self.busy_until.max(self.machine.clock.now()) + cost;
        self.busy_until
    }
}

impl Hosted for Reducer {
    fn built(&mut self) -> Option<Result<usize, Cause>> {
        if self.machine.state().broken_model {
            return Some(Err(Cause::Stopped));
        }
        Some(Ok(self.denoiser.delay()))
    }

    fn send(&mut self, job: Job) -> Result<(), Cause> {
        let (cost, forget_cost) = {
            let state = self.machine.state();
            if state.dead {
                return Err(Cause::Stopped);
            }
            (state.cost, state.forget_cost)
        };
        match job {
            Job::Denoise(mut block) => {
                assert!(self.answer.is_none(), "a block sent before the last one");
                self.denoiser.denoise(&mut block);
                self.answer = Some((self.work(cost), block));
            }
            Job::Forget => {
                push_out(self.denoiser.as_mut());
                self.work(forget_cost);
            }
        }
        Ok(())
    }

    fn answer(&mut self, patience: Duration) -> Result<Option<Block>, Cause> {
        if self.machine.state().dead {
            return Err(Cause::Stopped);
        }
        let now = self.machine.clock.now();
        let ready_at = self.answer.as_ref().map_or(Duration::MAX, |(at, _)| *at);
        let wait = ready_at.saturating_sub(now).min(patience);
        self.machine.clock.advance(wait);
        self.machine.state().waited += wait;
        if let Some(meanwhile) = &mut *self.machine.meanwhile.lock().expect("simulated machine") {
            meanwhile();
        }
        if ready_at > now + wait {
            return Ok(None);
        }
        Ok(self.answer.take().map(|(_, block)| block))
    }
}
