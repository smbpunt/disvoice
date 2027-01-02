//! Mirror loop: polls the file at regular intervals, applies
//! its changes live (F81), and rewrites it when a client changes the
//! configuration (F80).

use std::sync::Arc;
use std::time::Duration;

use tokio::sync::{mpsc, oneshot};
use tokio::task::JoinHandle;
use tokio::time::MissedTickBehavior;

use super::boot::Booted;
use super::settle::{FileState, Settled};
use super::sync::{BaseDecision, FileChange, FileDecision, Mirror};
use super::watch::{Event, Watcher};
use super::{MirrorPaths, Work, apply_file, rewrite_from_base};
use crate::net::Context;

/// Polls between two tries to write a file that could not be: 30 seconds.
const POLLS_BEFORE_RETRY: u32 = 15;

/// Mirror loop in progress.
pub(crate) struct MirrorTask {
    stop: oneshot::Sender<()>,
    task: JoinHandle<()>,
}

impl MirrorTask {
    /// Stops the loop, after rewriting a pending change.
    pub(crate) async fn stop(self) {
        // The loop may have stopped by itself.
        let _ = self.stop.send(());
        if let Err(error) = self.task.await {
            tracing::warn!("mirror stopped: {error}");
        }
    }
}

/// State of the loop.
struct Runner {
    context: Arc<Context>,
    paths: MirrorPaths,
    mirror: Mirror,
    /// Returned by each poll; absent if the runtime is shutting down.
    watcher: Option<Watcher>,
    /// Last read error reported, so as not to repeat it.
    last_io_error: Option<String>,
    /// The admin was told that the file cannot be written, and it still was not.
    refusal_told: bool,
    /// Polls since the last try to write the file.
    polls: u32,
}

/// Starts the loop: polling every `period`, signals of the sessions.
pub(crate) fn spawn(
    context: Arc<Context>,
    paths: MirrorPaths,
    booted: Booted,
    signals: mpsc::Receiver<()>,
    period: Duration,
) -> MirrorTask {
    let runner = Runner {
        context,
        paths,
        refusal_told: booted.mirror.refusal().is_some(),
        mirror: booted.mirror,
        watcher: Some(booted.watcher),
        last_io_error: None,
        polls: 0,
    };
    let (stop, stopped) = oneshot::channel();
    let task = tokio::spawn(runner.run(signals, stopped, period));
    MirrorTask { stop, task }
}

impl Runner {
    async fn run(
        mut self,
        mut signals: mpsc::Receiver<()>,
        mut stopped: oneshot::Receiver<()>,
        period: Duration,
    ) {
        let mut ticks = tokio::time::interval(period);
        ticks.set_missed_tick_behavior(MissedTickBehavior::Delay);
        loop {
            tokio::select! {
                biased;
                _ = &mut stopped => {
                    if signals.try_recv().is_ok() {
                        self.on_base_change().await;
                    }
                    break;
                }
                Some(()) = signals.recv() => self.on_base_change().await,
                _ = ticks.tick() => {
                    if !self.on_tick().await {
                        break;
                    }
                }
            }
        }
    }

    /// One poll; false if the loop must stop.
    async fn on_tick(&mut self) -> bool {
        let Some(watcher) = self.watcher.take() else {
            return false;
        };
        let (watcher, event) = match watcher.poll().await {
            Ok(polled) => polled,
            Err(error) => {
                tracing::error!("configuration watching stopped: {error}");
                return false;
            }
        };
        self.watcher = Some(watcher);
        match event {
            Ok(event) => {
                self.last_io_error = None;
                self.on_event(event).await;
            }
            Err(error) => self.report_io(&error),
        }
        self.retry().await;
        true
    }

    /// Tries again to write a file that could not be, from time to time: its
    /// folder may have become writable (F629).
    async fn retry(&mut self) {
        self.polls = self.polls.saturating_add(1);
        if self.polls >= POLLS_BEFORE_RETRY && self.mirror.is_owed() {
            self.polls = 0;
            self.rewrite().await;
        }
    }

    fn report_io(&mut self, error: &std::io::Error) {
        let text = error.to_string();
        if self.last_io_error.as_ref() != Some(&text) {
            tracing::warn!("reading {}: {text}", self.paths.file.display());
            self.last_io_error = Some(text);
        }
    }

    async fn on_event(&mut self, event: Event) {
        match event {
            Event::Quiet => {}
            Event::Changed(text) => self.on_file(&text).await,
            Event::Missing => self.on_missing().await,
        }
    }

    async fn on_file(&mut self, text: &str) {
        match self.mirror.on_file(text) {
            FileDecision::Ignore => {}
            FileDecision::Reject(error) => {
                tracing::error!(
                    "{} invalid, ignored (the file is not modified): {error}",
                    self.paths.file.display()
                );
                self.mirror.reject();
            }
            FileDecision::Apply(change) => self.apply(change, text.to_owned()).await,
        }
    }

    /// Applies the changes of the file, whose content is `disk`, announces
    /// their effects to the sessions, then rewrites the file from the state.
    async fn apply(&mut self, change: FileChange, disk: String) {
        let path = self.paths.file.display().to_string();
        if change.network_changed {
            tracing::warn!(
                "[network] section modified in {path}: taken into account at the next \
                 restart only"
            );
        }
        let has_changes = !change.changes.is_empty();
        let total_quota = self.context.total_quota;
        if let Err(error) = crate::provisioning::check_total_quota(&change.changes, total_quota) {
            tracing::error!("{path} not applied (the file is not modified): {error}");
            self.mirror.reject();
            return;
        }
        let now = self.context.clock.now();
        let database = self.context.database.clone();
        let work = Work::Change(Box::new(self.mirror.record().clone()));
        let file = (change.file, Some(disk));
        match apply_file(&database, &self.paths, file, work, now).await {
            Ok(applied) => {
                if has_changes {
                    tracing::info!(
                        "configuration applied from {path}:\n{}",
                        applied.outcome.summary
                    );
                }
                self.settle(applied.settled);
                let effects = applied.outcome.effects;
                if let Err(error) = crate::provisioning::publish(&self.context, effects).await {
                    tracing::warn!("announcing the configuration of the file: {error:?}");
                }
            }
            Err(error) => {
                tracing::error!("{path} not applied (the file is not modified): {error}");
                self.mirror.reject();
            }
        }
    }

    /// A client changed the configuration: rewrite the file.
    async fn on_base_change(&mut self) {
        match self.mirror.on_base_change() {
            BaseDecision::Wait => tracing::info!(
                "{} invalid: configuration change rewritten once the file is fixed",
                self.paths.file.display()
            ),
            BaseDecision::Rewrite => self.rewrite().await,
        }
    }

    /// Brings the file up to the state.
    async fn rewrite(&mut self) {
        let disk = self.mirror.disk().map(str::to_owned);
        let database = self.context.database.clone();
        let record = self.mirror.record().clone();
        match rewrite_from_base(&database, &self.paths, record, disk).await {
            Ok(settled) => self.settle(settled),
            Err(error) => {
                tracing::error!("rewriting {}: {error}", self.paths.file.display());
            }
        }
    }

    /// File deleted: put back, up to date with the state.
    async fn on_missing(&mut self) {
        tracing::warn!(
            "{} deleted: rewritten from the server state",
            self.paths.file.display()
        );
        self.mirror.file_gone();
        self.rewrite().await;
    }

    /// Takes note of a synchronization. What the server wrote is not read
    /// again; a file that it cannot write is told once, until it can (F629).
    fn settle(&mut self, settled: Settled) {
        self.polls = 0;
        let path = &self.paths.file;
        match &settled.file {
            FileState::UpToDate => {
                if std::mem::take(&mut self.refusal_told) {
                    tracing::info!("{} can be written again: up to date", path.display());
                }
                if let (Some(watcher), Some(text)) = (self.watcher.as_mut(), &settled.disk) {
                    watcher.accept_own(text);
                }
            }
            FileState::Refused(refusal) => {
                if !std::mem::replace(&mut self.refusal_told, true) {
                    refusal.warn(path);
                }
            }
            FileState::Edited => {}
        }
        self.mirror.settle(settled);
    }
}
