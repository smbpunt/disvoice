//! Retention (F258, F368): at startup, every hour and right after a setting
//! change, each channel loses the messages and files older than it keeps,
//! and the conversations the messages older than `keep` of
//! `[direct_messages]`.
//! What leaves is decided by `plan::plan` with a `retention` target; a
//! pinned message and its files are spared. One log line per pass that
//! removes something.
//!
//! The passes run one at a time in a single task: the requests that arrive
//! during a pass merge into one more pass, and the server waits for the
//! pass under way when it stops.

use std::sync::Arc;
use std::time::Duration;

use disvoice_protocol::{CleanupCount, CleanupTarget, ErrorCode};
use tokio::sync::{mpsc, oneshot};
use tokio::task::JoinHandle;
use tokio::time::{Instant, Interval, MissedTickBehavior};

use super::apply::{self, Cleaner};
use super::plan::{self, Reach};
use crate::net::Context;
use crate::rights::ChannelRules;
use crate::server_info::{LayoutStore, SettingsStore, StoredChannel};
use crate::storage::StoreError;

/// Asks the retention task for a pass.
#[derive(Debug, Clone)]
pub(crate) struct RetentionTrigger(mpsc::Sender<()>);

impl RetentionTrigger {
    /// Asks for a pass after a setting change. A request already waiting
    /// covers this one; a stopped task ignores it.
    pub(crate) fn request(&self) {
        // Full: a pass is already asked for. Closed: the server stops.
        let _ = self.0.try_send(());
    }
}

/// Retention task, not started yet.
#[derive(Debug)]
pub(crate) struct RetentionTask {
    requests: mpsc::Receiver<()>,
    period: Duration,
}

/// Retention task under way.
#[derive(Debug)]
pub(crate) struct RunningRetention {
    stop: oneshot::Sender<()>,
    task: JoinHandle<()>,
}

impl RetentionTask {
    /// Task with a pass every `period` after the startup one; a zero period
    /// keeps only the startup pass and the requested ones.
    pub(crate) fn new(period: Duration) -> (RetentionTrigger, Self) {
        let (trigger, requests) = mpsc::channel(1);
        (RetentionTrigger(trigger), Self { requests, period })
    }

    /// Starts the task: a pass right away (startup), then one per period or
    /// request.
    pub(crate) fn spawn(self, context: Arc<Context>) -> RunningRetention {
        let (stop, stopped) = oneshot::channel();
        let task = tokio::spawn(self.run(context, stopped));
        RunningRetention { stop, task }
    }

    async fn run(mut self, context: Arc<Context>, mut stopped: oneshot::Receiver<()>) {
        let mut ticks = (!self.period.is_zero()).then(|| {
            let mut ticks = tokio::time::interval_at(Instant::now() + self.period, self.period);
            ticks.set_missed_tick_behavior(MissedTickBehavior::Delay);
            ticks
        });
        loop {
            retention_pass(&context).await;
            tokio::select! {
                biased;
                _ = &mut stopped => break,
                Some(()) = self.requests.recv() => {}
                () = next_tick(&mut ticks) => {}
            }
        }
    }
}

impl RunningRetention {
    /// Stops the task, after the pass under way if any.
    pub(crate) async fn stop(self) {
        let _ = self.stop.send(());
        if let Err(error) = self.task.await {
            tracing::warn!("retention task ended badly: {error}");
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

/// Retention target of a channel.
fn target_of((channel, rules): (&StoredChannel, &ChannelRules)) -> CleanupTarget {
    CleanupTarget::Retention {
        channel_id: channel.id,
        keep_files: rules.keep_files,
        keep_messages: rules.keep_messages,
    }
}

/// Applies `targets`, each read only if it may remove something (`plan::
/// reach`); returns what left.
async fn retain(context: &Context, targets: Vec<CleanupTarget>) -> CleanupCount {
    let mut total = CleanupCount::default();
    let now = context.clock.now();
    for target in targets
        .into_iter()
        .filter(|t| plan::reach(*t, now) != Reach::Nothing)
    {
        match apply::run(context, target, Cleaner::Server).await {
            Ok(count) => plan::add(&mut total, count),
            // Channel deleted meanwhile.
            Err(ErrorCode::NotFound) => {}
            // The target of a conversation is never logged (F330).
            Err(error) => tracing::warn!("retention not fully applied: {error:?}"),
        }
    }
    if total != CleanupCount::default() {
        tracing::info!(
            "retention: {} messages and {} files removed ({} bytes)",
            total.messages,
            total.files,
            total.bytes
        );
    }
    total
}

/// Retention pass on every channel, then on the direct messages with the
/// one duration of the server, whether they are enabled or not (F368);
/// then the storage alert is computed again (F260).
async fn retention_pass(context: &Context) {
    let read = context
        .database
        .call(|db| Ok::<_, StoreError>((db.channels_now()?, db.server_settings()?.direct_keep)))
        .await;
    match read {
        Ok(Ok((channels, keep))) => {
            let channels = channels.iter().map(target_of);
            let targets = channels.chain(plan::direct_retention(keep)).collect();
            retain(context, targets).await;
        }
        Ok(Err(error)) | Err(error) => tracing::warn!("retention pass skipped: {error}"),
    }
    crate::files::refresh_alert(context).await;
}
