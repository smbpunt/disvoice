//! `yt-dlp`, the real [`Extractor`]. One process per request, with the same
//! options, an empty environment and a folder of its own; bounded in number,
//! duration, memory and output, and killed with everything it started.

use std::ffi::OsString;
use std::fmt::Display;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use disvoice_protocol::companion::{
    CompanionFailure, CompanionHealth, CompanionVersion, FoundVideos,
};
use disvoice_protocol::{PlaybackCount, PlaybackSearch, PlaylistId, VideoId};
use tokio::sync::{AcquireError, OwnedSemaphorePermit, Semaphore, mpsc, watch};
use tokio::time::{Instant, timeout};

use crate::extractor::{Description, Extractor, Listing, SoundPart};
use crate::settings::Engine;

mod answer;
mod arguments;
mod gate;
mod health;
mod known;
pub mod limits;
mod process;
mod reason;
mod run;
mod sound;
mod stream;

pub(crate) use gate::delay;
pub use gate::{Gate, RefusalWatch, SystemClock, WallClock};

use arguments::Job;
use gate::{Heard, Pass};
use health::{Asked, Tracker};
use known::{Known, Memory};
use limits::KernelLimits;
use process::Launch;
use reason::Reason;
use run::Output;

/// Runs of `yt-dlp` at the same time, sounds not included.
const PLACES: usize = 3;

/// Bounds of the runs.
#[derive(Debug, Clone, Copy)]
pub struct RunLimits {
    /// Longest duration, sounds not included; longest silence of a sound.
    pub duration: Duration,
    /// Longest duration of the download of a sound: six hours of music in an
    /// hour, on a line of 1 Mbit/s.
    pub sound: Duration,
    /// Sounds downloaded at the same time. They have places of their own: a
    /// search never waits for them.
    pub sound_places: usize,
    /// Links asked for a sound, as long as YouTube refuses them.
    pub tries: usize,
    /// Private memory of each process, in bytes (Linux only).
    pub memory: u64,
    /// The same when a JavaScript engine runs, which needs much more.
    pub engine_memory: u64,
    /// Processes and threads of the account of this program. The kernel counts
    /// everything this account runs: only for an account that does nothing
    /// else. `None`: no limit.
    pub processes: Option<u64>,
}

impl Default for RunLimits {
    fn default() -> Self {
        Self {
            duration: Duration::from_secs(30),
            sound: Duration::from_secs(3600),
            sound_places: 5,
            tries: 3,
            memory: 256 << 20,
            engine_memory: 1 << 30,
            processes: None,
        }
    }
}

/// What never changes from a run to the next.
#[derive(Debug, Clone)]
pub struct YtDlpSettings {
    /// This program, started again with [`limits::LAUNCHER_ARGUMENT`].
    pub launcher: PathBuf,
    /// Folder of the runs, private, emptied at each start of the program.
    pub work: PathBuf,
    /// JavaScript engine of the admin, for the last try.
    pub engine: Option<Engine>,
    /// Bounds.
    pub limits: RunLimits,
    /// What everything that asks YouTube goes through, trials of a new version
    /// included.
    pub gate: Arc<Gate>,
}

/// Why a `yt-dlp` is not used.
#[derive(Debug, thiserror::Error)]
pub enum InstallError {
    /// It does not run.
    #[error("yt-dlp does not run: {0}")]
    Broken(String),
    /// It runs, but does not say its version.
    #[error("yt-dlp does not give its version")]
    NoVersion,
}

/// Waits for a place. The semaphores are never closed: no error in practice.
async fn place(places: &Arc<Semaphore>) -> Result<OwnedSemaphorePermit, AcquireError> {
    Arc::clone(places).acquire_owned().await
}

/// What the end of a run says of the address of this machine.
fn heard(failure: Option<Reason>) -> Heard {
    match failure {
        None => Heard::Answer,
        Some(Reason::AddressRefused) => Heard::Refusal,
        Some(reason) if reason.is_answer() => Heard::Answer,
        Some(_) => Heard::Nothing,
    }
}

/// Version of `yt-dlp` in use, and how it is doing.
#[derive(Default)]
struct State {
    executable: Option<PathBuf>,
    tracker: Tracker,
    memory: Memory,
}

/// The real extractor.
pub struct YtDlp {
    settings: YtDlpSettings,
    places: Arc<Semaphore>,
    sound_places: Arc<Semaphore>,
    /// One JavaScript engine at a time: it takes most of the memory.
    engine_place: Arc<Semaphore>,
    state: Mutex<State>,
    health: watch::Sender<CompanionHealth>,
}

impl YtDlp {
    /// An extractor without `yt-dlp` yet: see [`YtDlp::install`].
    pub fn new(settings: YtDlpSettings) -> Self {
        let state = State::default();
        let (health, _) = watch::channel(state.tracker.health());
        Self {
            places: Arc::new(Semaphore::new(PLACES)),
            sound_places: Arc::new(Semaphore::new(settings.limits.sound_places)),
            settings,
            engine_place: Arc::new(Semaphore::new(1)),
            state: Mutex::new(state),
            health,
        }
    }

    /// Another extractor with the same settings but its own bounds, without
    /// `yt-dlp` yet: a version is tried on it without a word to the server,
    /// nor a place taken from the requests. There is still one JavaScript
    /// engine at a time for both, and one gate to YouTube.
    pub fn beside(&self, bounds: impl FnOnce(RunLimits) -> RunLimits) -> Self {
        let mut settings = self.settings.clone();
        settings.limits = bounds(settings.limits);
        Self {
            engine_place: Arc::clone(&self.engine_place),
            ..Self::new(settings)
        }
    }

    /// Uses the `yt-dlp` at this absolute path from the next request on,
    /// once it has given its version. The runs in progress keep theirs. What
    /// was wrong with the previous one is forgotten.
    pub async fn install(&self, executable: &Path) -> Result<CompanionVersion, InstallError> {
        self.replace(executable, Tracker::installed).await
    }

    /// The same for a version that was not seen to work: what is wrong stays
    /// said, until a request succeeds.
    pub async fn install_unproved(
        &self,
        executable: &Path,
    ) -> Result<CompanionVersion, InstallError> {
        self.replace(executable, Tracker::installed_unproved).await
    }

    /// Does YouTube refuse this machine for now? Then nothing is asked.
    pub(crate) fn is_refused(&self) -> bool {
        self.settings.gate.refusal().left().is_some()
    }

    /// Leave to ask YouTube, to be asked for once the run has its place.
    async fn pass(&self) -> Result<Pass, Reason> {
        let pass = self.settings.gate.pass().await;
        pass.map_err(|_closed| Reason::AddressRefused)
    }

    /// What the server is told of `reason`.
    fn failure(&self, reason: Reason) -> CompanionFailure {
        // The wait of a late refusal can be over: ask again at once.
        let left = self.settings.gate.refusal().left();
        reason.failure(left.unwrap_or_else(|| delay(1)))
    }

    /// Says to the server whether the last look for a new version succeeded.
    pub fn update_ended(&self, success: bool) {
        self.change(|state| state.tracker.update_ended(success));
    }

    async fn replace(
        &self,
        executable: &Path,
        installed: impl FnOnce(&mut Tracker, CompanionVersion),
    ) -> Result<CompanionVersion, InstallError> {
        let arguments = ["--ignore-config", "--no-plugin-dirs", "--version"];
        let launch = self.launch(executable, arguments.map(OsString::from).into(), None);
        let broken = |error: &dyn Display| InstallError::Broken(error.to_string());
        let place = place(&self.places).await.map_err(|error| broken(&error))?;
        let (output, _) = run::run(launch, self.settings.limits.duration, vec![place]).await;
        let output = output.map_err(|error| broken(&error))?;
        if !output.success {
            // Nothing was received yet: its words are safe to repeat.
            let said = output.stderr.lines().last().unwrap_or("it says nothing");
            return Err(broken(&said));
        }
        let said = String::from_utf8_lossy(&output.stdout);
        let version = CompanionVersion::new(said.trim()).map_err(|_| InstallError::NoVersion)?;
        self.change(|state| {
            state.executable = Some(executable.to_owned());
            installed(&mut state.tracker, version.clone());
            state.memory = Memory::default();
        });
        Ok(version)
    }

    fn launch(
        &self,
        executable: &Path,
        arguments: Vec<OsString>,
        engine: Option<&Engine>,
    ) -> Launch {
        let limits = self.settings.limits;
        Launch {
            launcher: self.settings.launcher.clone(),
            executable: executable.to_owned(),
            arguments,
            limits: KernelLimits {
                memory: engine.map_or(limits.memory, |_| limits.engine_memory),
                processes: limits.processes,
            },
            work: self.settings.work.clone(),
            info: None,
        }
    }

    /// Asks once without JavaScript, then once with the engine of the admin
    /// if it can change the answer.
    async fn ask<T>(
        &self,
        job: Job<'_>,
        read: impl Fn(&Output) -> Result<T, Reason>,
    ) -> Result<T, CompanionFailure> {
        let mut result = self.run_once(job, None, &read).await;
        if let (Err(first), Some(engine), Job::Describe(_)) = (&result, &self.settings.engine, job)
            && first.depends_on_the_client()
        {
            // Bounded with the wait for its place: when many videos want the
            // engine, the first reason is worth more than no answer in time.
            let again = self.run_once(job, Some(engine), &read);
            match timeout(self.settings.limits.duration, again).await {
                Ok(Ok(answer)) => result = Ok(answer),
                Ok(Err(second)) if second.is_precise() => result = Err(second),
                Ok(Err(_)) | Err(_) => {}
            }
        }
        let reason = result.as_ref().err().copied();
        self.change(|state| state.tracker.ended(Asked::Answer, reason));
        result.map_err(|reason| self.failure(reason))
    }

    async fn run_once<T>(
        &self,
        job: Job<'_>,
        engine: Option<&Engine>,
        read: impl Fn(&Output) -> Result<T, Reason>,
    ) -> Result<T, Reason> {
        let Some(executable) = self.state().executable.clone() else {
            return Err(Reason::Internal);
        };
        let launch = self.launch(&executable, job.arguments(engine), engine);
        let internal = |_| Reason::Internal;
        // The engine first: waiting for it must not keep a place.
        let mut permits = Vec::with_capacity(2);
        if engine.is_some() {
            permits.push(place(&self.engine_place).await.map_err(internal)?);
        }
        permits.push(place(&self.places).await.map_err(internal)?);
        let pass = self.pass().await?;
        let name = job.name();
        let (output, permits) = run::run(launch, self.settings.limits.duration, permits).await;
        let answer = match output {
            Ok(mut output) => {
                output.stderr = reason::without_the_request(&output.stderr, job);
                read(&output).inspect_err(|reason| match (reason, job) {
                    // The words of a search come back in its errors.
                    (Reason::Unknown, Job::Describe(_) | Job::List(_)) => {
                        tracing::warn!("{name}: {}", reason::loggable(&output.stderr));
                    }
                    _ => tracing::info!("{name}: {reason:?}"),
                })
            }
            Err(error) => Err(Reason::of_run(&error, job)),
        };
        pass.heard(heard(answer.as_ref().err().copied())).await;
        // Only now: what waits for a place must know what was heard.
        drop(permits);
        answer
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Changes the state, and announces its health if it is not the same.
    fn change(&self, change: impl FnOnce(&mut State)) {
        let mut state = self.state();
        change(&mut state);
        let new = state.tracker.health();
        self.health.send_if_modified(|health| {
            let changed = *health != new;
            *health = new;
            changed
        });
    }
}

impl Extractor for YtDlp {
    async fn describe(&self, video: &VideoId) -> Result<Description, CompanionFailure> {
        let known = self
            .ask(Job::Describe(video), |output| Known::read(output, video))
            .await?;
        let description = known.description.clone();
        self.state().memory.keep(video, known, Instant::now());
        Ok(description)
    }

    async fn search(&self, text: &PlaybackSearch) -> Result<FoundVideos, CompanionFailure> {
        self.ask(Job::Search(text), answer::search).await
    }

    async fn list(
        &self,
        playlist: &PlaylistId,
        limit: PlaybackCount,
    ) -> Result<Listing, CompanionFailure> {
        self.ask(Job::List(playlist), |output| answer::list(output, limit))
            .await
    }

    async fn sound(
        &self,
        video: &VideoId,
        parts: mpsc::Sender<SoundPart>,
    ) -> Result<(), CompanionFailure> {
        let downloaded = self.download(video, &parts).await;
        downloaded.map_err(|reason| self.failure(reason))
    }

    fn health(&self) -> watch::Receiver<CompanionHealth> {
        self.health.subscribe()
    }

    fn refusal(&self) -> RefusalWatch {
        self.settings.gate.refusal()
    }
}
