//! The only way to YouTube (F564): every run of `yt-dlp` that contacts it goes
//! through this gate, those that try a new version included. Once YouTube
//! refuses the address of this machine, nothing more leaves for a while.

use std::fmt;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use disvoice_protocol::{MAX_YOUTUBE_WAIT_MS, RetryDelay};
use tokio::sync::{Mutex, watch};
use tokio::task::spawn_blocking;
use tokio::time::{Instant, sleep_until};

mod kept;
mod rule;

pub use kept::{SystemClock, WallClock};
pub(super) use rule::Heard;

use kept::Kept;
use rule::{Admission, Leave, Rule};

/// YouTube refuses the address of this machine: nothing was asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Closed;

/// The gate, shared by everything that asks YouTube.
pub struct Gate {
    rule: watch::Sender<Rule>,
    clock: Arc<dyn WallClock>,
    /// Held during a write: the last one says how things stand.
    kept: Mutex<Kept>,
}

impl Gate {
    /// The gate as the previous start left it in `folder`, which exists.
    /// Blocks.
    pub fn open(folder: &Path, clock: Arc<dyn WallClock>) -> Arc<Self> {
        let kept = Kept::new(folder);
        let left = kept.read(clock.now());
        if let Some(left) = left.filter(|left| !left.is_zero()) {
            say(left);
        }
        let rule = Rule::new(left.map(|left| Instant::now() + left));
        Arc::new(Self {
            rule: watch::Sender::new(rule),
            clock,
            kept: Mutex::new(kept),
        })
    }

    /// Waits for leave to ask YouTube one thing. Call it last, once the run
    /// has its place: what waited for one must not leave after a refusal.
    pub(super) async fn pass(self: &Arc<Self>) -> Result<Pass, Closed> {
        let mut changes = self.rule.subscribe();
        loop {
            changes.mark_unchanged();
            let mut admission = Admission::Refused;
            self.rule.send_if_modified(|rule| {
                admission = rule.ask(Instant::now());
                // Nobody waits for a request to leave.
                false
            });
            match admission {
                Admission::Granted(leave) => {
                    return Ok(Pass {
                        gate: Arc::clone(self),
                        leave: Some(leave),
                    });
                }
                Admission::Refused => return Err(Closed),
                // Fails when the gate is gone: it is not.
                Admission::Wait => changes.changed().await.map_err(|_| Closed)?,
            }
        }
    }

    /// Has YouTube answered since its last refusal?
    pub(super) fn is_open(&self) -> bool {
        self.rule.borrow().refusal().is_none()
    }

    /// The wait in progress, and what becomes of it.
    pub(super) fn refusal(&self) -> RefusalWatch {
        RefusalWatch {
            rule: Some(self.rule.subscribe()),
            said: None,
        }
    }

    /// Takes what was heard into account. Did it open or close the gate?
    fn ended(&self, leave: Leave, heard: Heard) -> bool {
        let mut changed = false;
        self.rule.send_if_modified(|rule| {
            let (before, now) = (*rule, Instant::now());
            rule.ended(leave, heard, now);
            changed = rule.refusal() != before.refusal();
            if let Some(until) = rule.wait(now).filter(|_| changed) {
                say(until - now);
            }
            *rule != before
        });
        changed
    }

    /// Writes how things stand now, whatever they were when this was asked.
    async fn keep(&self) {
        let kept = self.kept.lock().await;
        let refusal = self.rule.borrow().refusal();
        let left = |until: Instant| until.saturating_duration_since(Instant::now());
        let until = refusal.map(|until| self.clock.now() + left(until));
        let file = kept.clone();
        let written = spawn_blocking(move || file.write(until)).await;
        if let Err(error) = written.map_err(std::io::Error::other).flatten() {
            tracing::warn!("wait for YouTube not written, a restart forgets it: {error}");
        }
    }
}

impl fmt::Debug for Gate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Gate({:?})", *self.rule.borrow())
    }
}

/// Tells the admin.
fn say(wait: Duration) {
    let minutes = wait.as_secs().div_ceil(60);
    tracing::warn!("YouTube refuses the address of this machine: nothing asked for {minutes} min");
}

/// Leave to ask YouTube one thing. Dropped without [`Pass::heard`], nothing
/// was heard.
pub(super) struct Pass {
    gate: Arc<Gate>,
    leave: Option<Leave>,
}

impl Pass {
    /// Says what YouTube answered. Requests that want to leave know it at
    /// once; it is on the disk at the end.
    pub(super) async fn heard(mut self, heard: Heard) {
        let Some(leave) = self.leave.take() else {
            return;
        };
        if self.gate.ended(leave, heard) {
            let gate = Arc::clone(&self.gate);
            // Written even if the request is abandoned in the meantime.
            let written = tokio::spawn(async move { gate.keep().await });
            // Only fails if the program is stopping.
            let _ = written.await;
        }
    }
}

impl Drop for Pass {
    fn drop(&mut self) {
        if let Some(leave) = self.leave.take() {
            self.gate.ended(leave, Heard::Nothing);
        }
    }
}

/// Whether YouTube refuses the address of this machine, and when that
/// changes.
#[derive(Debug, Clone)]
pub struct RefusalWatch {
    /// `None`: it never does.
    rule: Option<watch::Receiver<Rule>>,
    /// End of the wait said last.
    said: Option<Instant>,
}

impl RefusalWatch {
    /// For a source that is never refused.
    pub fn never() -> Self {
        Self {
            rule: None,
            said: None,
        }
    }

    /// What is left of the wait now, at least 1 ms; `None`: there is none.
    pub fn left(&mut self) -> Option<RetryDelay> {
        let now = Instant::now();
        self.said = self.until(now);
        self.said.map(|until| {
            let millis = (until - now).as_nanos().div_ceil(1_000_000);
            let millis = u64::try_from(millis).unwrap_or(MAX_YOUTUBE_WAIT_MS);
            delay(millis)
        })
    }

    /// Waits until a wait starts or ends since the last [`Self::left`]; for
    /// ever if that cannot happen. Can be abandoned.
    pub async fn changed(&mut self) {
        loop {
            let until = self.until(Instant::now());
            if until != self.said {
                return;
            }
            let over = async {
                match until {
                    Some(until) => sleep_until(until).await,
                    None => std::future::pending().await,
                }
            };
            let Some(rule) = &mut self.rule else {
                return std::future::pending().await;
            };
            tokio::select! {
                Ok(()) = rule.changed() => {}
                () = over => {}
            }
        }
    }

    fn until(&mut self, now: Instant) -> Option<Instant> {
        self.rule.as_mut()?.borrow_and_update().wait(now)
    }
}

/// A delay in the bounds of the protocol.
pub(crate) fn delay(millis: u64) -> RetryDelay {
    RetryDelay::new(millis.clamp(1, MAX_YOUTUBE_WAIT_MS)).expect("just put within its bounds")
}

#[cfg(test)]
mod tests;
