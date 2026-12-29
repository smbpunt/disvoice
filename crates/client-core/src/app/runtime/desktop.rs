//! The system's desktop integration, driven by the engine (F350 to F356):
//! the icon, its menu and the badge follow the model, set only when they
//! change; the registration for the launch at session start is read and
//! changed outside the engine task (a system call of tens of
//! milliseconds, T116). Quitting ends here too: every server
//! disconnected, the icon taken away, then the interface told.

use std::sync::Arc;

use tokio::task::JoinHandle;

use super::Engine;
use super::visit::now;
use crate::app::command::DesktopCommand;
use crate::app::command::NotifyCommand;
use crate::app::model::autostart::AutostartOutcome;
use crate::app::model::desktop::DesktopShown;
use crate::desktop::{
    AppBadge, Autostart, AutostartError, LaunchOrigin, MotionSetting, Notifier, QuietHours,
    ScreenAwake, TrayIcon,
};

/// The system's desktop integration given at launch.
pub struct DesktopBackend {
    /// Icon near the clock; its clicks go where its maker sends them.
    pub tray: Box<dyn TrayIcon>,
    /// Dock or taskbar badge.
    pub badge: Box<dyn AppBadge>,
    /// Registration for the launch at session start.
    pub autostart: Arc<dyn Autostart>,
    /// How this run was started (F355).
    pub launch: LaunchOrigin,
    /// The system's notifications (F341); asked for its authorization
    /// when the engine starts (F348).
    pub notifier: Box<dyn Notifier>,
    /// The system's "Do not disturb" mode (F344), read by the engine
    /// outside its tasks.
    pub quiet: Arc<dyn QuietHours>,
    /// The screen kept on (F489), asked for by the engine outside its
    /// tasks.
    pub awake: Arc<dyn ScreenAwake>,
    /// The system's request for fewer animations (F497), read by the engine
    /// outside its tasks.
    pub motion: Arc<dyn MotionSetting>,
}

/// What the system offers, for the model at launch.
pub(super) struct Offered {
    pub(super) tray: bool,
    pub(super) autostart: bool,
    pub(super) launch: LaunchOrigin,
}

/// The icon, the badge and the registration, with what they show.
pub(super) struct DesktopDriver {
    backend: Option<DesktopBackend>,
    shown: Option<DesktopShown>,
    /// Reading of the registration in progress, kept across the wake-ups
    /// of the engine.
    reading: Option<JoinHandle<AutostartOutcome>>,
    /// Next order, while one is in progress: the system's calls never
    /// overlap, a later click being applied after an earlier one.
    queued: Option<Option<bool>>,
}

impl DesktopDriver {
    /// Without a backend, nothing is shown and nothing is available.
    pub(super) fn new(mut backend: Option<DesktopBackend>) -> (Self, Offered) {
        // First launch: the system asks the user; afterwards, its answer
        // is only read again (F348).
        if let Some(backend) = &mut backend {
            backend.notifier.authorize(true);
        }
        let offered = match &backend {
            Some(backend) => Offered {
                tray: backend.tray.available(),
                autostart: backend.autostart.available(),
                launch: backend.launch,
            },
            None => Offered {
                tray: false,
                autostart: false,
                launch: LaunchOrigin::User,
            },
        };
        let driver = Self {
            backend,
            shown: None,
            reading: None,
            queued: None,
        };
        (driver, offered)
    }

    /// Whether there is anything to show.
    pub(super) fn is_on(&self) -> bool {
        self.backend.is_some()
    }

    /// Shows what the model wants, what changed only.
    pub(super) fn follow(&mut self, wanted: DesktopShown) {
        let Some(backend) = &mut self.backend else {
            return;
        };
        let shown = self.shown.as_ref();
        if shown.is_none_or(|shown| shown.voice != wanted.voice) {
            backend.tray.show(wanted.voice);
        }
        if shown.is_none_or(|shown| shown.menu != wanted.menu) {
            backend.tray.set_menu(&wanted.menu);
        }
        if shown.is_none_or(|shown| shown.badge != wanted.badge) {
            backend.badge.show(wanted.badge);
        }
        self.shown = Some(wanted);
    }

    /// The system's notifications (F341, F348): calls that never wait.
    pub(super) fn notify(&mut self, command: NotifyCommand) {
        let Some(backend) = &mut self.backend else {
            return;
        };
        match command {
            NotifyCommand::Authorize => backend.notifier.authorize(false),
            NotifyCommand::Show(notification) => backend.notifier.show(&notification),
            NotifyCommand::OpenSettings => backend.notifier.open_settings(),
        }
    }

    /// Reads the registration (`None`), or changes it then reads it, outside
    /// the engine task. While an order is in progress, this one waits for
    /// it; a change is never replaced by a mere reading.
    fn start(&mut self, change: Option<bool>) {
        if self.reading.is_some() {
            if change.is_some() || self.queued.is_none() {
                self.queued = Some(change);
            }
            return;
        }
        let Some(backend) = &self.backend else {
            return;
        };
        let autostart = Arc::clone(&backend.autostart);
        self.reading = Some(tokio::task::spawn_blocking(move || {
            let refused = change.and_then(|on| autostart.set(on).err());
            AutostartOutcome {
                reading: autostart.enabled(),
                refused,
            }
        }));
    }

    /// Lets go of the icon and the badge: on Windows, the icon leaves the
    /// notification area before the process ends (F356).
    /// Letting go may wait a little for the system's thread (Windows):
    /// outside the engine task.
    async fn close(&mut self) {
        let Some(backend) = self.backend.take() else {
            return;
        };
        if let Err(error) = tokio::task::spawn_blocking(move || drop(backend)).await {
            tracing::warn!("desktop integration not closed: {error}");
        }
    }

    /// Whether a reading is in progress.
    pub(super) fn reading(&self) -> bool {
        self.reading.is_some()
    }

    /// The last reading, once no order waits: a reading followed by an
    /// order is already out of date. Cancel safe.
    pub(super) async fn next(&mut self) -> AutostartOutcome {
        loop {
            let Some(reading) = &mut self.reading else {
                return std::future::pending().await;
            };
            let result = reading.await;
            self.reading = None;
            match self.queued.take() {
                Some(change) => self.start(change),
                // A reading that panicked: its error is said, the box
                // unchanged.
                None => {
                    return result.unwrap_or_else(|error| AutostartOutcome {
                        reading: Err(AutostartError::System(error.to_string())),
                        refused: None,
                    });
                }
            }
        }
    }
}

impl Engine {
    pub(super) fn desktop_command(&mut self, command: DesktopCommand) {
        match command {
            DesktopCommand::ReadAutostart => self.desktop.start(None),
            DesktopCommand::SetAutostart(on) => self.desktop.start(Some(on)),
        }
    }

    /// The icon and the badge follow the model (F351, F354).
    pub(super) fn follow_desktop(&mut self) {
        if self.desktop.is_on() {
            let wanted = self.model.desktop_shown(&self.manager);
            self.desktop.follow(wanted);
        }
    }

    /// Quitting (F356): the last visit recorded (F167), the screen free to
    /// sleep again (F489), every server disconnected, the icon taken away, then the screen that tells the
    /// interface to end.
    pub(super) async fn finish_quit(&mut self) {
        let commands = self.model.visit_recorded(now());
        self.execute(commands).await;
        self.awake.close().await;
        self.manager.disconnect_all().await;
        self.desktop.close().await;
        self.model.quit_done();
        self.publish_view();
    }
}
