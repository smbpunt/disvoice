//! What the icon's window keeps: the icon in place or tried again, its
//! image, the last menu, the last balloon. On the window's thread only.

use std::sync::{Arc, mpsc};

use disvoice_client_core::desktop::{
    NotifierEvent, NotifierEvents, TrayEvent, TrayEvents, TrayMenu, TrayVoice,
};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Shell::{
    NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIIF_INFO, NIIF_NOSOUND, NIM_ADD,
    NIM_DELETE, NIM_MODIFY, NIM_SETVERSION, NOTIFYICON_VERSION_4, NOTIFYICONDATAW,
    Shell_NotifyIconW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    KillTimer, RegisterWindowMessageW, SetTimer, WM_APP,
};
use windows::core::w;

use super::icon::{OwnedIcon, small_side};
use super::{Balloon, Order};
use crate::notify::copy_utf16;

/// Message the icon sends to its window.
pub(super) const TRAY_MESSAGE: u32 = WM_APP + 1;
/// Identifier of the icon within its window.
const TRAY_ID: u32 = 1;
/// Timer that tries the icon again while the notification area refuses it.
pub(super) const RETRY_TIMER: usize = 1;
/// Period of those tries, in milliseconds.
const RETRY_EVERY: u32 = 2_000;
/// Tries before giving up: a minute.
const RETRIES: u32 = 30;

/// What the icon's window keeps, in its user data.
pub(super) struct State {
    data: NOTIFYICONDATAW,
    /// The image to show.
    voice: TrayVoice,
    /// The image in `data`: whose it is, its side in pixels, and its icon.
    drawn: Option<(TrayVoice, usize, OwnedIcon)>,
    pub(super) menu: TrayMenu,
    pub(super) events: TrayEvents,
    pub(super) orders: mpsc::Receiver<Order>,
    /// `TaskbarCreated`: Explorer started or restarted; 0 if the system
    /// refused to name it.
    pub(super) taskbar_created: u32,
    /// Tries left while the notification area refuses the icon; 0 when
    /// none is planned.
    left: u32,
    /// Key of the last balloon, and where its click goes.
    balloon: Option<(String, Arc<NotifierEvents>)>,
}

impl State {
    pub(super) fn new(window: HWND, events: TrayEvents, orders: mpsc::Receiver<Order>) -> Self {
        let mut data = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: window,
            uID: TRAY_ID,
            uCallbackMessage: TRAY_MESSAGE,
            ..NOTIFYICONDATAW::default()
        };
        for (slot, unit) in data.szTip.iter_mut().zip("Disvoice".encode_utf16()) {
            *slot = unit;
        }
        Self {
            data,
            voice: TrayVoice::OutOfVoice,
            drawn: None,
            menu: TrayMenu { groups: Vec::new() },
            events,
            orders,
            // SAFETY: a static null-terminated name.
            taskbar_created: unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) },
            left: 0,
            balloon: None,
        }
    }

    /// Shows the image of `voice`; already shown, the system is not called.
    /// Refused while the icon is not in place, which then takes this image
    /// when added.
    pub(super) fn show(&mut self, voice: TrayVoice) {
        self.voice = voice;
        self.rescale();
    }

    /// Draws the image again if the scale of the screen changed.
    pub(super) fn rescale(&mut self) {
        if !self.draw() {
            return;
        }
        self.data.uFlags = NIF_ICON;
        // SAFETY: `data` is filled, with its size, and its icon is alive.
        let _ = unsafe { Shell_NotifyIconW(NIM_MODIFY, &self.data) };
    }

    /// Puts the image to show in `data`, at the present size; whether it
    /// changed. The former one is freed: the shell has its own copy.
    fn draw(&mut self) -> bool {
        let side = small_side();
        if let Some((voice, drawn, _)) = &self.drawn
            && (*voice, *drawn) == (self.voice, side)
        {
            return false;
        }
        let Some(icon) = OwnedIcon::of_voice(self.voice, side) else {
            tracing::warn!("image of the notification area icon refused");
            return false;
        };
        self.data.hIcon = icon.handle();
        self.drawn = Some((self.voice, side, icon));
        true
    }

    /// The icon leaves the notification area; not in place, the call fails,
    /// nothing more.
    pub(super) fn remove(&self) {
        // SAFETY: `data` is filled, with its size.
        let _ = unsafe { Shell_NotifyIconW(NIM_DELETE, &self.data) };
    }

    /// Shows a notification as the icon's balloon, without sound (F347);
    /// refused while the icon is not in place.
    pub(super) fn balloon(&mut self, balloon: Balloon) {
        self.data.uFlags = NIF_INFO;
        self.data.dwInfoFlags = NIIF_INFO | NIIF_NOSOUND;
        copy_utf16(&mut self.data.szInfoTitle, &balloon.title);
        copy_utf16(&mut self.data.szInfo, &balloon.text);
        // SAFETY: `data` is filled, with its size.
        let _ = unsafe { Shell_NotifyIconW(NIM_MODIFY, &self.data) };
        self.balloon = Some((balloon.key, balloon.events));
    }

    /// A click on the last balloon: its key goes to the client.
    pub(super) fn balloon_clicked(&mut self) {
        if let Some((key, events)) = self.balloon.take() {
            events(NotifierEvent::Clicked(key));
        }
    }

    /// Adds the icon, at launch and at each `TaskbarCreated`; refused, it
    /// is tried again every [`RETRY_EVERY`] ms.
    pub(super) fn place(&mut self, window: HWND) {
        if self.add() {
            self.placed(window);
        } else if self.left == 0 {
            self.left = RETRIES;
            // SAFETY: our window, on its thread; the timer ends with it.
            unsafe { SetTimer(Some(window), RETRY_TIMER, RETRY_EVERY, None) };
        }
    }

    /// One more try; the last one refused, the client is told.
    pub(super) fn retry(&mut self, window: HWND) {
        if self.left == 0 {
            return;
        }
        if self.add() {
            self.placed(window);
            return;
        }
        self.left -= 1;
        if self.left == 0 {
            // SAFETY: the timer set by `place` on our window.
            let _ = unsafe { KillTimer(Some(window), RETRY_TIMER) };
            (self.events)(TrayEvent::Available(false));
        }
    }

    fn placed(&mut self, window: HWND) {
        if self.left > 0 {
            self.left = 0;
            // SAFETY: the timer set by `place` on our window.
            let _ = unsafe { KillTimer(Some(window), RETRY_TIMER) };
        }
        (self.events)(TrayEvent::Available(true));
    }

    fn add(&mut self) -> bool {
        // An icon still there (`TaskbarCreated` also follows a change of
        // scale) is taken away first.
        self.remove();
        // The image at the present scale, drawn again only if it changed.
        // None at all: an icon nobody sees would not bring the window back.
        self.draw();
        if self.drawn.is_none() {
            return false;
        }
        // `NIF_SHOWTIP`: version 4 shows the tip only when asked.
        self.data.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP | NIF_SHOWTIP;
        // SAFETY: `data` is filled, with its size, and its icon is alive.
        if !unsafe { Shell_NotifyIconW(NIM_ADD, &self.data) }.as_bool() {
            return false;
        }
        // Version 4: the event in the low word of `lParam`, the menu's
        // anchor in `wParam` (`notify`).
        self.data.Anonymous.uVersion = NOTIFYICON_VERSION_4;
        // SAFETY: as above.
        let _ = unsafe { Shell_NotifyIconW(NIM_SETVERSION, &self.data) };
        true
    }
}

#[cfg(test)]
mod tests {
    use windows::Win32::System::Threading::{GR_USEROBJECTS, GetCurrentProcess, GetGuiResources};

    use super::*;

    fn state() -> State {
        let (_, orders) = mpsc::channel();
        State::new(HWND::default(), Box::new(|_| {}), orders)
    }

    /// F351: the same state again keeps the image in place, so that the
    /// system is not called; another one, or another scale, replaces it.
    #[test]
    fn an_image_is_drawn_again_only_when_it_changes() {
        let mut state = state();
        assert!(state.draw(), "first image");
        assert!(!state.draw(), "same state");
        state.voice = TrayVoice::Speaking;
        assert!(state.draw(), "another state");
        assert!(!state.draw());
        let shown = state.data.hIcon;
        // As left by another scale of the screen.
        if let Some((_, side, _)) = &mut state.drawn {
            *side += 4;
        }
        assert!(state.draw(), "another scale");
        assert!(!shown.is_invalid() && !state.data.hIcon.is_invalid());
        assert_eq!(
            state.drawn.as_ref().map(|drawn| drawn.1),
            Some(small_side())
        );
    }

    /// F351: a voice that comes and goes for hours leaves no icon behind.
    #[test]
    fn a_replaced_icon_is_freed() {
        // SAFETY: the handle of this process, which needs no closing; the
        // call only counts.
        let count = || unsafe { GetGuiResources(GetCurrentProcess(), GR_USEROBJECTS) };
        let mut state = state();
        let before = count();
        for _ in 0..500 {
            state.show(TrayVoice::Speaking);
            state.show(TrayVoice::InVoice);
            state.show(TrayVoice::OutOfVoice);
        }
        // The other tests of this process open a few windows meanwhile.
        let after = count();
        assert!(after < before + 200, "{before} then {after} objects");
    }
}
