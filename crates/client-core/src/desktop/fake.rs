//! Test implementations of the desktop contracts: what the engine shows
//! is recorded, what the system answers is set by the test. Shared
//! between the engine and the test by cloning.

use std::sync::{Arc, Mutex, MutexGuard};

use super::{
    AppBadge, Autostart, AutostartError, Badge, Notifier, SystemNotification, TrayIcon, TrayLook,
    TrayMenu,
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
    looks: Arc<Mutex<Vec<TrayLook>>>,
    menu: Arc<Mutex<Option<TrayMenu>>>,
}

impl FakeTray {
    /// Icon of a system that has one (`true`) or not.
    pub(crate) fn new(available: bool) -> Self {
        Self {
            available,
            looks: Arc::default(),
            menu: Arc::default(),
        }
    }

    /// Last image shown.
    pub(crate) fn look(&self) -> Option<TrayLook> {
        lock(&self.looks).last().copied()
    }

    /// Number of images shown so far.
    pub(crate) fn shown(&self) -> usize {
        lock(&self.looks).len()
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

    fn show(&mut self, look: TrayLook) {
        lock(&self.looks).push(look);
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
/// system's settings would).
#[derive(Clone)]
pub(crate) struct FakeAutostart {
    available: bool,
    registered: Arc<Mutex<bool>>,
}

impl FakeAutostart {
    /// Registration of a system that has one (`true`) or not, not
    /// registered.
    pub(crate) fn new(available: bool) -> Self {
        Self {
            available,
            registered: Arc::default(),
        }
    }

    /// Whether the client is registered.
    pub(crate) fn registered(&self) -> bool {
        *lock(&self.registered)
    }

    /// The registration changed outside the client.
    pub(crate) fn set_by_system(&self, on: bool) {
        *lock(&self.registered) = on;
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
