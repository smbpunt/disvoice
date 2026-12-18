//! The sweeps of the drop folder (F274): one at startup, then one per
//! period, in a single task; asked to stop, it stops between two files. A
//! sweep walks the folder, keeps the files to look at (`rules::Memory`),
//! and imports them one by one; it logs one line per file kept out for good
//! (once per version of the file while the server runs) and at most one
//! summary line for the files kept out for now.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use tokio::sync::oneshot;
use tokio::sync::oneshot::error::TryRecvError;
use tokio::task::JoinHandle;
use tokio::time::{Instant, Interval, MissedTickBehavior};

use super::import::{ImportError, Outcome, content, import};
use super::rules::{Examined, Found, Known, Memory, Refusal, Settled, Tally, screen};
use super::scan::scan;
use super::store::Out;
use super::thumbnail::Drawer;
use crate::net::Context;
use crate::server_info::{ServerSettings, SettingsStore};
use crate::storage::StoreError;

/// Sweep task of the drop folder, not started yet.
#[derive(Debug)]
pub(crate) struct DepositTask {
    root: PathBuf,
    period: Duration,
    sweeps: Arc<AtomicU64>,
    decodings: Arc<AtomicU64>,
}

/// Sweep task under way.
#[derive(Debug)]
pub(crate) struct RunningDeposit {
    stop: oneshot::Sender<()>,
    task: JoinHandle<()>,
    sweeps: Arc<AtomicU64>,
    decodings: Arc<AtomicU64>,
}

impl DepositTask {
    /// Sweeps of `root` every `period` after the startup one; a zero period
    /// keeps only the startup sweep.
    pub(crate) fn new(root: PathBuf, period: Duration) -> Self {
        Self {
            root,
            period,
            sweeps: Arc::default(),
            decodings: Arc::default(),
        }
    }

    /// Starts the task.
    pub(crate) fn spawn(self, context: Arc<Context>) -> RunningDeposit {
        let (stop, stopped) = oneshot::channel();
        let sweeps = Arc::clone(&self.sweeps);
        let decodings = Arc::clone(&self.decodings);
        let task = tokio::spawn(self.run(context, stopped));
        RunningDeposit {
            stop,
            task,
            sweeps,
            decodings,
        }
    }

    async fn run(self, context: Arc<Context>, mut stopped: oneshot::Receiver<()>) {
        let Some(drawer) = Drawer::new(Arc::clone(&self.decodings)) else {
            tracing::error!("GIF drop folder: no thumbnail, folder not swept");
            return;
        };
        let mut ticks = (!self.period.is_zero()).then(|| {
            let mut ticks = tokio::time::interval_at(Instant::now() + self.period, self.period);
            ticks.set_missed_tick_behavior(MissedTickBehavior::Delay);
            ticks
        });
        let mut memory = Memory::default();
        let place = (self.root.as_path(), &drawer);
        loop {
            let finished = sweep(&context, place, &mut memory, &mut stopped).await;
            self.sweeps.fetch_add(1, Ordering::Relaxed);
            if !finished {
                break;
            }
            tokio::select! {
                biased;
                _ = &mut stopped => break,
                () = next_tick(&mut ticks) => {}
            }
        }
    }
}

impl RunningDeposit {
    /// Number of sweeps done, the one stopped between two files included.
    pub(crate) fn sweeps(&self) -> u64 {
        self.sweeps.load(Ordering::Relaxed)
    }

    /// Number of first frames decoded, failed ones included.
    pub(crate) fn decodings(&self) -> u64 {
        self.decodings.load(Ordering::Relaxed)
    }

    /// Stops the task, at the latest once the file under way is imported.
    pub(crate) async fn stop(self) {
        let _ = self.stop.send(());
        if let Err(error) = self.task.await {
            tracing::warn!("GIF drop folder task ended badly: {error}");
        }
    }
}

async fn next_tick(ticks: &mut Option<Interval>) {
    match ticks {
        Some(ticks) => {
            ticks.tick().await;
        }
        None => std::future::pending().await,
    }
}

/// The files of the folder, or `None` (logged) if it cannot be read.
async fn walk(root: &Path) -> Option<Vec<Found>> {
    let root = root.to_path_buf();
    match tokio::task::spawn_blocking(move || scan(&root)).await {
        Ok(Ok(found)) => Some(found),
        Ok(Err(error)) => {
            tracing::warn!("GIF drop folder unreadable: {error}");
            None
        }
        Err(error) => {
            tracing::warn!("GIF drop folder walk stopped: {error}");
            None
        }
    }
}

/// Settings now.
async fn read_settings(context: &Context) -> Result<ServerSettings, StoreError> {
    context
        .database
        .call(|store| store.server_settings())
        .await?
}

/// Has the server asked the task to stop (or dropped it)?
fn asked_to_stop(stopped: &mut oneshot::Receiver<()>) -> bool {
    !matches!(stopped.try_recv(), Err(TryRecvError::Empty))
}

/// One sweep of the folder; `false` if a stop was asked between two files.
async fn sweep(
    context: &Context,
    (root, drawer): (&Path, &Drawer),
    memory: &mut Memory,
    stopped: &mut oneshot::Receiver<()>,
) -> bool {
    let Some(found) = walk(root).await else {
        return true;
    };
    let settings = match read_settings(context).await {
        Ok(settings) => settings,
        Err(error) => {
            tracing::warn!("GIF drop folder not swept: {error}");
            return true;
        }
    };
    let examined = memory.plan(found, settings.limits.max_file_bytes.get());
    let mut tally = Tally::default();
    for file in examined {
        if asked_to_stop(stopped) {
            return false;
        }
        let screened = screen((settings.gif_library, settings.limits), file.found.size);
        let (settled, known) = match screened {
            Ok(()) => examine(context, (root, drawer), &file, &mut tally).await,
            Err(refusal) => (kept_out(&file.found, refusal, &mut tally), None),
        };
        memory.settle(&file.found, settled, known);
    }
    if let Some(line) = tally.line() {
        tracing::warn!("{line}");
    }
    true
}

/// Reads `file` unless a former sweep did, then imports it; what is now
/// known of it, and what was read of it if it is kept out for now (neither
/// read nor decoded again while it does not change).
async fn examine(
    context: &Context,
    (root, drawer): (&Path, &Drawer),
    file: &Examined,
    tally: &mut Tally,
) -> (Settled, Option<Known>) {
    let found = &file.found;
    let read = match file.known.clone() {
        Some(known) => Ok(Ok(known)),
        None => content(&root.join(&found.relative), found.size)
            .await
            .map(|read| read.map(Known::read)),
    };
    let mut known = match read {
        Ok(Ok(known)) => known,
        Ok(Err(outcome)) => return (settled(found, Ok(outcome), tally), None),
        Err(error) => return (settled(found, Err(error), tally), None),
    };
    let outcome = import(context, (root, found), &mut known, drawer).await;
    let settled = settled(found, outcome, tally);
    let kept = (settled == Settled::Blocked).then_some(known);
    (settled, kept)
}

/// What is known of `file` after `outcome`; logged.
fn settled(file: &Found, outcome: Result<Outcome, ImportError>, tally: &mut Tally) -> Settled {
    let path = file.relative.display();
    match outcome {
        Ok(Outcome::Imported(name, None)) => {
            tracing::info!("GIF drop folder: {path} imported as \"{}\"", name.as_str());
            Settled::Done
        }
        Ok(Outcome::Imported(name, Some(unusable))) => {
            let name = name.as_str();
            tracing::warn!(
                "GIF drop folder: {path} imported as \"{name}\" with a grey thumbnail: {unusable}"
            );
            Settled::Done
        }
        Ok(Outcome::Out(Out::Known)) => Settled::Done,
        Ok(Outcome::Out(Out::Refused(refusal))) => kept_out(file, refusal, tally),
        Ok(Outcome::Changed) => Settled::Waiting,
        Err(error) if error.is_lasting() => {
            tracing::warn!("GIF drop folder: {path} ignored: {error}");
            Settled::Unreadable
        }
        Err(error) => {
            tracing::warn!("GIF drop folder: {path} not imported, tried again later: {error}");
            Settled::Waiting
        }
    }
}

/// A file that does not enter: counted for the summary if for now, logged
/// once if for good.
fn kept_out(file: &Found, refusal: Refusal, tally: &mut Tally) -> Settled {
    let path = file.relative.display();
    match refusal {
        Refusal::Blocked(blocked) => {
            tally.add(blocked);
            Settled::Blocked
        }
        Refusal::TooLarge(max) => {
            tracing::warn!(
                "GIF drop folder: {path} ignored, above the maximum file size ({max} bytes)"
            );
            Settled::TooLarge(max)
        }
        Refusal::NotAGif => {
            tracing::warn!("GIF drop folder: {path} ignored, not a GIF");
            Settled::NotAGif
        }
    }
}
