//! The engine loop: it waits for the next thing to handle (an action, a
//! server event, an answer, a timer...), lets the model decide, then
//! settles the effects and publishes the screen.

use std::path::PathBuf;
use std::time::Duration;

use tokio::sync::{mpsc, oneshot};
use tokio::time::Interval;

use super::inbound::Inbound;
use super::prepare::Prepared;
use super::visit::now;
use super::{Answer, Engine};
use crate::app::command::Command;
use crate::app::intent::Intent;
use crate::app::model::bodies::drawn::Messages;
use crate::app::model::bodies::wakes::{after_event, after_intent};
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

/// Refresh of "typing…" while someone is shown writing (F327): the line
/// goes at most this long after its 6 s.
const TYPING_REFRESH: Duration = Duration::from_millis(500);

/// What woke the engine.
struct Woken {
    kind: WokenBy,
    /// What the model asks to do.
    commands: Vec<Command>,
    /// What it does to the displayed messages.
    messages: Messages,
}

/// What a wake-up may change outside the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WokenBy {
    /// An action, an event, an answer: anything may have changed.
    Event,
    /// A refresh of the screen (level, logs, transfers, pictures to try
    /// again): the icon, the badge and the videos in sight cannot change.
    Refresh,
}

impl Woken {
    /// The displayed messages are drawn again, unless said otherwise by
    /// [`Self::leaving`].
    fn event(commands: Vec<Command>) -> Self {
        Self {
            kind: WokenBy::Event,
            commands,
            messages: Messages::Redrawn,
        }
    }

    /// As [`Self::event`], for a refresh.
    fn refresh(commands: Vec<Command>) -> Self {
        Self {
            kind: WokenBy::Refresh,
            ..Self::event(commands)
        }
    }

    fn leaving(self, messages: Messages) -> Self {
        Self { messages, ..self }
    }
}

/// Timer that skips the missed ticks.
pub(super) fn ticker(period: Duration) -> Interval {
    let mut ticker = tokio::time::interval(period);
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    ticker
}

/// What the engine receives from outside, and its own timers.
pub(super) struct Inbox {
    pub(super) intents: mpsc::UnboundedReceiver<Inbound>,
    pub(super) answered: mpsc::UnboundedReceiver<Answer>,
    pub(super) visits: mpsc::UnboundedReceiver<oneshot::Sender<()>>,
    level: Interval,
    logs: Interval,
    moved: Interval,
    photos: Interval,
    typing: Interval,
}

impl Inbox {
    pub(super) fn new(
        intents: mpsc::UnboundedReceiver<Inbound>,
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
            typing: ticker(TYPING_REFRESH),
        }
    }
}

impl Engine {
    /// Runs until the interface lets go of the engine, or "Quit" (F356).
    pub(super) async fn run(mut self, mut inbox: Inbox) {
        let mut start = self.model.visit_started(now());
        start.extend(self.model.start());
        self.execute(start).await;
        self.follow_presence();
        self.quiet.follow(self.model.wants_quiet());
        self.follow_desktop();
        self.publish_view();
        while let Some(woken) = self.next_commands(&mut inbox).await {
            self.model.woken(woken.messages, &woken.commands);
            self.settle(woken.commands).await;
            match woken.kind {
                WokenBy::Event => {
                    self.follow_desktop();
                    let awake = self.model.wants_screen_awake(&self.manager);
                    self.awake.follow(awake);
                }
                // The icon, the badge and what keeps the screen on cannot
                // change on a refresh: they are not computed again 20 times
                // a second.
                WokenBy::Refresh => {}
            }
            self.publish_view();
            if self.model.quitting() {
                self.finish_quit().await;
                break;
            }
        }
        self.stop().await;
    }

    /// Waits for the next thing to handle; `None` once the interface is
    /// gone.
    async fn next_commands(&mut self, inbox: &mut Inbox) -> Option<Woken> {
        // `settle` then takes the alert off, or asks for the image; the banner
        // of what plays has only to be drawn again.
        let due = [
            self.model.unheard_changes_in(),
            self.model.theme_image_due_in(),
            self.model.banner_moves_in(&self.manager),
        ];
        let due = due.into_iter().flatten().min();
        let resized = self.model.videos_settle_in();
        let player = self.model.playback_due_in();
        let woken = tokio::select! {
            inbound = inbox.intents.recv() => match inbound? {
                Inbound::Intent(intent) => self.intent(intent),
                // The audio chain has received the result of the previous
                // action: the cut it announced ends.
                Inbound::Settled(ticket) => {
                    drop(ticket);
                    Woken::refresh(Vec::new())
                }
            },
            Some(event) = self.manager.next_event() => self.server_event(&event).await,
            Some(done) = inbox.visits.recv() => Woken::event(self.record_visit(done).await),
            Some((server, purpose, result)) = inbox.answered.recv() => Woken::event(
                self.model.request_answered(server, purpose, result, &self.manager)
            ),
            Some((server, asked, result)) = self.asks.next() => {
                if let Ok(message) = &result {
                    self.manager.reply_received(server, message);
                }
                Woken::event(self.model.reply_arrived(server, (asked, result), &self.manager))
            }
            Some(action) = self.input.next_hit() => {
                Woken::event(self.model.shortcut_pressed(action, &self.manager))
            }
            Some(result) = self.exports.next() => Woken::event(self.logs_exported(result)),
            Some(done) = self.preparations.next() => Woken::event(match done {
                Prepared::File(done) => self.model.file_prepared(done, &self.manager),
                Prepared::Photo((ticket, outcome)) => self.model.photo_prepared(ticket, outcome),
                Prepared::Theme((ticket, outcome)) => self.model.theme_prepared(ticket, outcome),
            }),
            Some(event) = self.transfers.next() => {
                let commands = self.model.transfer_event(event, &self.manager);
                self.start_waiting();
                Woken::event(commands)
            }
            wake = self.share.next_wake() => Woken::event(self.share_wake(wake).await),
            event = self.audio.next_event() => Woken::event(self.audio_event(event)),
            reading = self.idle.next(), if self.idle.is_on() => self.idle_read(reading),
            mode = self.quiet.next(), if self.quiet.is_on() => {
                self.model.quiet_read(mode);
                Woken::refresh(Vec::new())
            }
            motion = self.motion.next(), if self.motion.reading() => {
                if let Some(motion) = motion {
                    self.model.desktop.motion = motion;
                }
                Woken::refresh(Vec::new())
            }
            outcome = self.desktop.next(), if self.desktop.reading() => {
                self.model.autostart_done(outcome);
                Woken::event(Vec::new())
            }
            _ = inbox.moved.tick(), if self.transfers.active() => Woken::refresh(self.transfers_moved()),
            _ = inbox.photos.tick(), if self.model.photo_retry_waiting() => {
                Woken::refresh(self.model.settle_photos(&self.manager))
            }
            _ = inbox.typing.tick(), if self.model.typing_shown() || self.model.saved_shown() => {
                self.model.typing_tick();
                Woken::refresh(Vec::new())
            }
            () = tokio::time::sleep(due.unwrap_or_default()), if due.is_some() => {
                Woken::refresh(Vec::new())
            }
            () = tokio::time::sleep(resized.unwrap_or_default()), if resized.is_some() => {
                Woken::event(self.model.settle_videos(&self.manager))
            }
            () = tokio::time::sleep(player.unwrap_or_default()), if player.is_some() => {
                Woken::refresh(self.model.playback_tick(&self.manager))
            }
            _ = inbox.level.tick(), if self.model.wants_level() => self.level_tick(),
            _ = inbox.logs.tick(), if self.model.wants_logs() => self.logs_tick().await,
        };
        Some(woken)
    }

    fn intent(&mut self, intent: Intent) -> Woken {
        let messages = after_intent(&intent);
        Woken::event(self.model.handle_intent(intent, &self.manager)).leaving(messages)
    }

    /// A server event, for the model and the screen share.
    async fn server_event(&mut self, event: &ServerEvent) -> Woken {
        let mut commands = self.model.handle_event(event, &self.manager);
        commands.extend(self.share_message(event).await);
        Woken::event(commands).leaving(after_event(&event.kind))
    }

    fn logs_exported(&mut self, result: Result<PathBuf, String>) -> Vec<Command> {
        self.model.logs_exported(result);
        Vec::new()
    }

    fn transfers_moved(&mut self) -> Vec<Command> {
        self.model.transfers_progressed(&self.transfers.moved());
        Vec::new()
    }

    fn idle_read(&mut self, reading: IdleReading) -> Woken {
        self.model.idle_read(reading, &self.manager);
        Woken::event(Vec::new()).leaving(Messages::Kept)
    }

    fn level_tick(&mut self) -> Woken {
        if let Some(current) = self.audio.level() {
            self.model.set_level(current);
        }
        Woken::refresh(Vec::new()).leaving(Messages::Kept)
    }

    async fn logs_tick(&mut self) -> Woken {
        self.read_logs().await;
        Woken::refresh(Vec::new()).leaving(Messages::Kept)
    }

    /// After each wake-up: effects executed, themes followed, audio chain set, the alert
    /// "nobody hears you" taken off once it no longer holds, logs forgotten if no longer displayed, presence and the system's
    /// "Do not disturb" mode followed, its request for fewer animations read
    /// on the return to the foreground; the screen is published by the
    /// caller.
    async fn settle(&mut self, commands: Vec<Command>) {
        self.execute(commands).await;
        self.follow_themes().await;
        self.drive_audio().await;
        self.model.settle_unheard(&self.manager);
        self.forget_logs();
        self.follow_presence();
        self.quiet.follow(self.model.wants_quiet());
        self.motion.follow(self.model.desktop.foreground);
        self.follow_launcher();
        self.follow_own_videos();
    }

    /// The images of my own share and webcam are prepared for the call view
    /// that draws them (F459, F480).
    fn follow_own_videos(&mut self) {
        let place = self.model.share.place;
        let state = place.and_then(|(server, _)| self.manager.state(server));
        let me = state.map(|state| state.user_id());
        let share = self.model.own_share_in_sight(&self.manager);
        let webcam = self.model.own_webcam_in_sight(&self.manager);
        let of_mine = |shown| me.filter(|_| shown);
        self.share
            .follow_own_videos(of_mine(share), of_mine(webcam));
    }

    /// The engine lists, draws and prepares for the launcher only what it
    /// shows now.
    fn follow_launcher(&mut self) {
        let place = self.model.launcher.as_ref().map(|launcher| launcher.place);
        let state = place.and_then(|(server, _)| self.manager.state(server));
        let me = state.map(|state| state.user_id());
        let needs = self.model.launcher_needs(&self.manager);
        self.share.follow_launcher(needs, me);
    }

    /// The system is read only while the rule can change something; the
    /// status of the moment goes to every server (F284, F287).
    fn follow_presence(&mut self) {
        let wanted = self.model.follow_idle(&self.manager);
        self.idle.follow(wanted);
        self.manager
            .set_status(self.model.status_now(&self.manager));
    }

    /// Lets the screen sleep, closes the share, the cameras, the audio chain and the connections.
    async fn stop(mut self) {
        self.transfers.stop();
        self.awake.close().await;
        self.share.discard();
        self.share.drop_announced();
        self.share.webcam.release();
        self.share.give_up_wakes();
        self.share.close_screen().await;
        self.share.webcam.all_off().await;
        self.audio.stop(&mut self.bridge).await;
        self.manager.shutdown().await;
    }
}
