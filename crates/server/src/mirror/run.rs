//! Mirror loop: polls the file at regular intervals, applies
//! its changes live (F81), and rewrites it when a client changes the
//! configuration (F80).

use std::sync::Arc;
use std::time::Duration;

use tokio::sync::{mpsc, oneshot};
use tokio::task::JoinHandle;
use tokio::time::MissedTickBehavior;

use super::boot::Booted;
use super::sync::{BaseDecision, FileChange, FileDecision, Mirror};
use super::watch::{Event, Watcher};
use super::write::{blocking, write_atomic};
use super::{MirrorPaths, Work, apply_file, rewrite_from_base};
use crate::net::Context;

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
        mirror: booted.mirror,
        watcher: Some(booted.watcher),
        last_io_error: None,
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
        true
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
            FileDecision::Apply(change) => self.apply(change).await,
        }
    }

    /// Applies the changes of the file, announces their effects to the
    /// sessions, then rewrites the file from the state.
    async fn apply(&mut self, change: FileChange) {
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
        let revisions = self.context.layout_revisions.clone();
        let database = self.context.database.clone();
        let work = Work::Change(change.changes);
        match apply_file(&database, &self.paths, change.file, work, now, &revisions).await {
            Ok(applied) => {
                if has_changes {
                    tracing::info!(
                        "configuration applied from {path}:\n{}",
                        applied.outcome.summary
                    );
                }
                self.written(applied.written.as_deref());
                self.mirror.settle(applied.synced);
                let effects = applied.outcome.effects;
                if let Err(error) =
                    crate::provisioning::publish(&self.context, effects, applied.revision).await
                {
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
            BaseDecision::Rewrite => {
                let database = self.context.database.clone();
                let synced = self.mirror.synced().clone();
                match rewrite_from_base(&database, &self.paths, &synced).await {
                    Ok(Some(rewritten)) => {
                        self.written(Some(&rewritten.text));
                        self.mirror.settle(rewritten);
                    }
                    Ok(None) => {}
                    Err(error) => {
                        tracing::error!("rewriting {}: {error}", self.paths.file.display())
                    }
                }
            }
        }
    }

    /// File deleted: put back as synchronized, then up to date with the state.
    async fn on_missing(&mut self) {
        let synced = self.mirror.synced().clone();
        tracing::warn!(
            "{} deleted: rewritten from the server state",
            self.paths.file.display()
        );
        let (path, text) = (self.paths.file.clone(), synced.text.clone());
        if let Err(error) = blocking(move || write_atomic(&path, &text)).await {
            tracing::error!("rewriting {}: {error}", self.paths.file.display());
            return;
        }
        self.written(Some(&synced.text));
        self.mirror.settle(synced);
        self.on_base_change().await;
    }

    /// The server wrote `text`: the watching will not read it again.
    fn written(&mut self, text: Option<&str>) {
        if let (Some(watcher), Some(text)) = (self.watcher.as_mut(), text) {
            watcher.accept_own(text);
        }
    }
}
