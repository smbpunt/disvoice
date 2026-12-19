//! The engine loop: it waits for the next thing to handle (an action, a
//! server event, an answer, a timer...), lets the model decide, then
//! settles the effects and publishes the screen.

use std::path::PathBuf;
use std::time::Duration;

use tokio::sync::{mpsc, oneshot};
use tokio::time::Interval;

use super::prepare::Prepared;
use super::visit::now;
use super::{Answer, Engine};
use crate::app::command::Command;
use crate::app::intent::Intent;
use crate::presence::IdleReading;
use crate::servers::ServerEvent;

/// Refresh of the displayed microphone level (F20).
const LEVEL_REFRESH: Duration = Duration::from_millis(50);

/// Re-reading of the log file, log view open (F64).
const LOG_REFRESH: Duration = Duration::from_millis(300);

/// Refresh of the transfer bars (F237, F243).
const TRANSFER_REFRESH: Duration = Duration::from_millis(200);

/// Check of the profile pictures to try again after a passing failure
/// (F300); each is tried again 30 s after it failed at the earliest.
const PHOTO_RETRY_CHECK: Duration = Duration::from_secs(5);

/// Timer that skips the missed ticks.
pub(super) fn ticker(period: Duration) -> Interval {
    let mut ticker = tokio::time::interval(period);
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    ticker
}

/// What the engine receives from outside, and its own timers.
pub(super) struct Inbox {
    pub(super) intents: mpsc::UnboundedReceiver<Intent>,
    pub(super) answered: mpsc::UnboundedReceiver<Answer>,
    pub(super) visits: mpsc::UnboundedReceiver<oneshot::Sender<()>>,
    level: Interval,
    logs: Interval,
    moved: Interval,
    photos: Interval,
}

impl Inbox {
    pub(super) fn new(
        intents: mpsc::UnboundedReceiver<Intent>,
        answered: mpsc::UnboundedReceiver<Answer>,
        visits: mpsc::UnboundedReceiver<oneshot::Sender<()>>,
    ) -> Self {
        Self {
            intents,
            answered,
            visits,
            level: ticker(LEVEL_REFRESH),
            logs: ticker(LOG_REFRESH),
            moved: ticker(TRANSFER_REFRESH),
            photos: ticker(PHOTO_RETRY_CHECK),
        }
    }
}

impl Engine {
    /// Runs until the interface lets go of the engine.
    pub(super) async fn run(mut self, mut inbox: Inbox) {
        let mut start = self.model.visit_started(now());
        start.extend(self.model.start());
        self.execute(start).await;
        self.follow_presence();
        self.publish_view();
        while let Some(commands) = self.next_commands(&mut inbox).await {
            self.settle(commands).await;
        }
        self.stop().await;
    }

    /// Waits for the next thing to handle; `None` once the interface is
    /// gone.
    async fn next_commands(&mut self, inbox: &mut Inbox) -> Option<Vec<Command>> {
        let commands = tokio::select! {
            intent = inbox.intents.recv() => self.model.handle_intent(intent?, &self.manager),
            Some(event) = self.manager.next_event() => self.server_event(&event).await,
            Some(done) = inbox.visits.recv() => self.record_visit(done).await,
            Some((server, purpose, result)) = inbox.answered.recv() => {
                self.model.request_answered(server, purpose, result, &self.manager)
            }
            Some((server, asked, result)) = self.asks.next() => {
                self.model.reply_arrived(server, (asked, result), &self.manager)
            }
            Some(action) = self.input.next_hit() => {
                self.model.shortcut_pressed(action, &self.manager)
            }
            Some(result) = self.exports.next() => self.logs_exported(result),
            Some(done) = self.preparations.next() => match done {
                Prepared::File(done) => self.model.file_prepared(done, &self.manager),
                Prepared::Photo((ticket, outcome)) => self.model.photo_prepared(ticket, outcome),
            },
            Some(event) = self.transfers.next() => {
                let commands = self.model.transfer_event(event, &self.manager);
                self.start_waiting();
                commands
            }
            _ = inbox.moved.tick(), if self.transfers.active() => self.transfers_moved(),
            _ = inbox.photos.tick(), if self.model.photo_retry_waiting() => {
                self.model.settle_photos(&self.manager)
            }
            wake = self.share.next_wake() => self.share_wake(wake).await,
            event = self.audio.next_event() => self.audio_event(event),
            reading = self.idle.next(), if self.idle.is_on() => self.idle_read(reading),
            _ = inbox.level.tick(), if self.model.wants_level() => self.level_tick(),
            _ = inbox.logs.tick(), if self.model.wants_logs() => self.logs_tick().await,
        };
        Some(commands)
    }

    /// A server event, for the model and the screen share.
    async fn server_event(&mut self, event: &ServerEvent) -> Vec<Command> {
        let mut commands = self.model.handle_event(event, &self.manager);
        commands.extend(self.share_message(event).await);
        commands
    }

    fn logs_exported(&mut self, result: Result<PathBuf, String>) -> Vec<Command> {
        self.model.logs_exported(result);
        Vec::new()
    }

    fn transfers_moved(&mut self) -> Vec<Command> {
        self.model.transfers_progressed(&self.transfers.moved());
        Vec::new()
    }

    fn idle_read(&mut self, reading: IdleReading) -> Vec<Command> {
        self.model.idle_read(reading, &self.manager);
        Vec::new()
    }

    fn level_tick(&mut self) -> Vec<Command> {
        if let Some(current) = self.audio.level() {
            self.model.set_level(current);
        }
        Vec::new()
    }

    async fn logs_tick(&mut self) -> Vec<Command> {
        self.read_logs().await;
        Vec::new()
    }

    /// After each wake-up: effects executed, audio chain set,
    /// logs forgotten if no longer displayed, screen published.
    async fn settle(&mut self, commands: Vec<Command>) {
        self.execute(commands).await;
        self.drive_audio().await;
        self.forget_logs();
        self.follow_presence();
        self.publish_view();
    }

    /// The system is read only while the rule can change something; the
    /// status of the moment goes to every server (F284, F287).
    fn follow_presence(&mut self) {
        let wanted = self.model.follow_idle(&self.manager);
        self.idle.follow(wanted);
        self.manager
            .set_status(self.model.status_now(&self.manager));
    }

    /// Closes the share, the audio chain and the connections.
    async fn stop(mut self) {
        self.transfers.stop();
        self.share.discard();
        self.share.close_screen().await;
        self.audio.stop(&mut self.bridge).await;
        self.manager.shutdown().await;
    }
}
