//! Test implementations of the desktop contracts: what the engine shows
//! is recorded, what the system answers is set by the test. Shared
//! between the engine and the test by cloning.

use std::sync::{Arc, Mutex, MutexGuard};

use tokio::sync::watch;

use super::{
    AppBadge, Autostart, AutostartError, Badge, MotionPreference, MotionSetting, Notifier,
    QuietHours, QuietMode, ScreenAwake, SystemNotification, TrayIcon, TrayMenu, TrayVoice,
};

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Test icon: keeps every image shown and the last menu.
#[derive(Clone)]
pub(crate) struct FakeTray {
    available: bool,
    voices: Arc<Mutex<Vec<TrayVoice>>>,
    menu: Arc<Mutex<Option<TrayMenu>>>,
}

impl FakeTray {
    /// Icon of a system that has one (`true`) or not.
    pub(crate) fn new(available: bool) -> Self {
        Self {
            available,
            voices: Arc::default(),
            menu: Arc::default(),
        }
    }

    /// Last image shown.
    pub(crate) fn voice(&self) -> Option<TrayVoice> {
        lock(&self.voices).last().copied()
    }

    /// Number of images shown so far.
    pub(crate) fn shown(&self) -> usize {
        lock(&self.voices).len()
    }

    /// Last menu set.
    pub(crate) fn menu(&self) -> Option<TrayMenu> {
        lock(&self.menu).clone()
    }
}

impl TrayIcon for FakeTray {
    fn available(&self) -> bool {
        self.available
    }

    fn show(&mut self, voice: TrayVoice) {
        lock(&self.voices).push(voice);
    }

    fn set_menu(&mut self, menu: &TrayMenu) {
        *lock(&self.menu) = Some(menu.clone());
    }
}

/// Test badge: keeps the last badge shown.
#[derive(Clone, Default)]
pub(crate) struct FakeBadge {
    shown: Arc<Mutex<Option<Badge>>>,
}

impl FakeBadge {
    /// Last badge shown, if any.
    pub(crate) fn badge(&self) -> Option<Badge> {
        *lock(&self.shown)
    }
}

impl AppBadge for FakeBadge {
    fn show(&mut self, badge: Badge) {
        *lock(&self.shown) = Some(badge);
    }
}

/// Test notifier: keeps every notification shown and every request; the
/// test answers the authorization itself, as the system would.
#[derive(Clone, Default)]
pub(crate) struct FakeNotifier {
    shown: Arc<Mutex<Vec<SystemNotification>>>,
    asked: Arc<Mutex<Vec<bool>>>,
    settings_opened: Arc<Mutex<usize>>,
}

impl FakeNotifier {
    /// Notifications shown so far.
    pub(crate) fn shown(&self) -> Vec<SystemNotification> {
        lock(&self.shown).clone()
    }

    /// Each reading of the authorization, `true` when it asked first.
    pub(crate) fn asked(&self) -> Vec<bool> {
        lock(&self.asked).clone()
    }

    /// Times the system's settings were opened.
    pub(crate) fn settings_opened(&self) -> usize {
        *lock(&self.settings_opened)
    }
}

impl Notifier for FakeNotifier {
    fn authorize(&mut self, ask: bool) {
        lock(&self.asked).push(ask);
    }

    fn show(&mut self, notification: &SystemNotification) {
        lock(&self.shown).push(notification.clone());
    }

    fn open_settings(&mut self) {
        *lock(&self.settings_opened) += 1;
    }
}

/// Test registration: a flag the client sets, and the test too (as the
/// system's settings would). Its changes can be awaited: the client sets
/// it outside the engine task, and the screen does not always change
/// after (the box already shows the click).
#[derive(Clone)]
pub(crate) struct FakeAutostart {
    available: bool,
    registered: Arc<watch::Sender<bool>>,
}

impl FakeAutostart {
    /// Registration of a system that has one (`true`) or not, not
    /// registered.
    pub(crate) fn new(available: bool) -> Self {
        Self {
            available,
            registered: Arc::new(watch::Sender::new(false)),
        }
    }

    /// Whether the client is registered.
    pub(crate) fn registered(&self) -> bool {
        *self.registered.borrow()
    }

    /// Waits until the registration is `on`.
    pub(crate) async fn wait_registered(&self, on: bool) {
        let mut registered = self.registered.subscribe();
        // The sender lives in `self`: the channel cannot close.
        let _ = registered.wait_for(|registered| *registered == on).await;
    }

    /// The registration changed outside the client.
    pub(crate) fn set_by_system(&self, on: bool) {
        self.registered.send_replace(on);
    }
}

impl Autostart for FakeAutostart {
    fn available(&self) -> bool {
        self.available
    }

    fn enabled(&self) -> Result<bool, AutostartError> {
        if !self.available {
            return Err(AutostartError::Unavailable);
        }
        Ok(self.registered())
    }

    fn set(&self, on: bool) -> Result<(), AutostartError> {
        if !self.available {
            return Err(AutostartError::Unavailable);
        }
        self.set_by_system(on);
        Ok(())
    }
}

/// Test "Do not disturb" mode of the system: set by the test, as the
/// system's own switch would be.
#[derive(Clone)]
pub(crate) struct FakeQuiet {
    available: bool,
    mode: Arc<Mutex<QuietMode>>,
}

impl FakeQuiet {
    /// Mode of a system that can tell it (`true`) or not, off.
    pub(crate) fn new(available: bool) -> Self {
        Self {
            available,
            mode: Arc::default(),
        }
    }

    /// The mode changed on the system.
    pub(crate) fn set(&self, mode: QuietMode) {
        *lock(&self.mode) = mode;
    }
}

impl QuietHours for FakeQuiet {
    fn available(&self) -> bool {
        self.available
    }

    fn read(&self) -> QuietMode {
        *lock(&self.mode)
    }
}

/// What was asked of the test screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AwakeCall {
    Hold,
    Release,
}

/// Test screen: keeps every call, in order.
#[derive(Clone, Default)]
pub(crate) struct FakeAwake {
    calls: Arc<Mutex<Vec<AwakeCall>>>,
}

impl FakeAwake {
    /// Calls received so far.
    pub(crate) fn calls(&self) -> Vec<AwakeCall> {
        lock(&self.calls).clone()
    }
}

impl ScreenAwake for FakeAwake {
    fn hold(&self) {
        lock(&self.calls).push(AwakeCall::Hold);
    }

    fn release(&self) {
        lock(&self.calls).push(AwakeCall::Release);
    }
}

/// Test request for fewer animations: set by the test, as the system's own
/// switch would be; counts its readings.
#[derive(Clone, Default)]
pub(crate) struct FakeMotion {
    setting: Arc<Mutex<MotionPreference>>,
    readings: Arc<Mutex<usize>>,
}

impl FakeMotion {
    /// The setting changed on the system.
    pub(crate) fn set(&self, motion: MotionPreference) {
        *lock(&self.setting) = motion;
    }

    /// Readings so far.
    pub(crate) fn readings(&self) -> usize {
        *lock(&self.readings)
    }
}

impl MotionSetting for FakeMotion {
    fn read(&self) -> MotionPreference {
        *lock(&self.readings) += 1;
        *lock(&self.setting)
    }
}
