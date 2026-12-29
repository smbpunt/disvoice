//! Test reducers, driven by the test: none depends on the
//! machine's speed (construction held until the green light, reducer
//! frozen until the test releases it).

use super::Denoiser;
use crate::audio::BLOCK_SAMPLES;

/// Multiplies the signal by a factor, stateless.
pub(crate) struct Scale(pub(crate) f32);

impl Denoiser for Scale {
    fn denoise(&mut self, block: &mut [f32; BLOCK_SAMPLES]) {
        for sample in block.iter_mut() {
            *sample *= self.0;
        }
    }

    fn delay(&self) -> usize {
        0
    }
}

/// Hands back each block `blocks` blocks later, untouched: known delay, and
/// a memory that would give back everything it heard.
pub(crate) struct Delayed(std::collections::VecDeque<[f32; BLOCK_SAMPLES]>);

impl Delayed {
    pub(crate) fn new(blocks: usize) -> Self {
        Self(vec![[0.0; BLOCK_SAMPLES]; blocks].into())
    }
}

impl Denoiser for Delayed {
    fn denoise(&mut self, block: &mut [f32; BLOCK_SAMPLES]) {
        self.0.push_back(*block);
        if let Some(oldest) = self.0.pop_front() {
            *block = oldest;
        }
    }

    fn delay(&self) -> usize {
        self.0.len() * BLOCK_SAMPLES
    }
}

#[cfg(feature = "deepfilter")]
pub(crate) use advanced::*;
#[cfg(feature = "deepfilter")]
pub(crate) use simulated::Simulated;

#[cfg(feature = "deepfilter")]
mod simulated;

#[cfg(feature = "deepfilter")]
mod advanced {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex, mpsc};
    use std::time::Duration;

    use super::{Denoiser, Scale};
    use crate::audio::clock::Clock;
    use crate::audio::denoise::advanced::Advanced;
    use crate::audio::denoise::hosted::{Build, ThreadHost};
    use crate::audio::{AudioError, BLOCK_SAMPLES};

    /// Construction of a test "Advanced" reducer.
    pub(crate) struct FakeBuild {
        build: Build,
        /// Number of constructions started.
        builds: Arc<AtomicUsize>,
    }

    impl FakeBuild {
        /// Immediate construction by `make`, counted.
        pub(crate) fn new(
            make: impl Fn() -> Result<Box<dyn Denoiser>, AudioError> + Send + Sync + 'static,
        ) -> Self {
            let builds = Arc::new(AtomicUsize::new(0));
            let counted = Arc::clone(&builds);
            let build: Build = Arc::new(move || {
                counted.fetch_add(1, Ordering::SeqCst);
                make()
            });
            Self { build, builds }
        }

        /// Construction by `make` held until the test's green light (a
        /// send on the returned queue; closing it makes the
        /// construction fail).
        pub(crate) fn gated(
            make: impl Fn() -> Box<dyn Denoiser> + Send + Sync + 'static,
        ) -> (Self, mpsc::Sender<()>) {
            let (go, gate) = mpsc::channel::<()>();
            let gate = Mutex::new(gate);
            let fake = Self::new(move || {
                let gate = gate.lock().expect("feu vert");
                gate.recv()
                    .map_err(|_| AudioError::Denoise("construction cancelled".into()))?;
                Ok(make())
            });
            (fake, go)
        }

        /// On a real thread, each block being awaited at most `patience`.
        pub(crate) fn advanced(&self, patience: Duration) -> Advanced {
            Advanced::new(self.host(), patience)
        }

        /// Same, the lates being dated by `clock`.
        pub(crate) fn on_clock(&self, patience: Duration, clock: Arc<dyn Clock>) -> Advanced {
            Advanced::on_clock(self.host(), patience, clock)
        }

        pub(crate) fn host(&self) -> Box<ThreadHost> {
            Box::new(ThreadHost(Arc::clone(&self.build)))
        }

        /// Constructions started so far.
        pub(crate) fn count(&self) -> usize {
            self.builds.load(Ordering::SeqCst)
        }
    }

    /// "Advanced" for the tests that do not choose it.
    pub(crate) fn absent() -> Advanced {
        failing().advanced(Duration::ZERO)
    }

    /// Failed construction (unreadable model).
    pub(crate) fn failing() -> FakeBuild {
        FakeBuild::new(|| Err(AudioError::Denoise("unreadable model".into())))
    }

    /// Stateful reducer: notes the first sample of each block received,
    /// then multiplies it by 0.25.
    pub(crate) struct Recorder(pub(crate) Arc<Mutex<Vec<f32>>>);

    impl Denoiser for Recorder {
        fn denoise(&mut self, block: &mut [f32; BLOCK_SAMPLES]) {
            self.0.lock().expect("fake's log").push(block[0]);
            Scale(0.25).denoise(block);
        }

        fn delay(&self) -> usize {
            0
        }
    }

    /// Reducer that answers (×0.25) the first `after` blocks, then freezes
    /// on each block until a send from the test (late response) or the
    /// closing of its queue.
    pub(crate) struct Stalling {
        answered: usize,
        after: usize,
        release: mpsc::Receiver<()>,
    }

    impl Denoiser for Stalling {
        fn denoise(&mut self, block: &mut [f32; BLOCK_SAMPLES]) {
            if self.answered >= self.after {
                let _ = self.release.recv();
            }
            self.answered += 1;
            Scale(0.25).denoise(block);
        }

        fn delay(&self) -> usize {
            0
        }
    }

    /// Immediate construction of a [`Stalling`]; the returned queue releases it.
    /// A later construction (new attempt) gives a reducer that does not
    /// freeze.
    pub(crate) fn stalling(after: usize) -> (FakeBuild, mpsc::Sender<()>) {
        let (release_tx, release) = mpsc::channel();
        let release = Mutex::new(Some(release));
        let fake = FakeBuild::new(move || {
            let taken = release.lock().expect("fake's queue").take();
            let release = taken.unwrap_or_else(|| mpsc::channel().1);
            Ok(Box::new(Stalling {
                answered: 0,
                after,
                release,
            }))
        });
        (fake, release_tx)
    }
}
