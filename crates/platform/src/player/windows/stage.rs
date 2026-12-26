//! The player in GPUI's window: its place, the keyboard, its end.
//!
//! GPUI calls us while it holds its own state, and laying or closing a window
//! sends messages to its neighbours at once: GPUI would receive them in the
//! middle of its work (T202). So nothing here touches a window when asked: the
//! wish is kept, a message is posted, and the work is done when the message
//! comes back from the loop, on the same thread.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use disvoice_client_core::player::PlayerFrame;
use webview2_com::Microsoft::Web::WebView2::Win32::{ICoreWebView2, ICoreWebView2Controller};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetFocus, SetFocus};
use windows::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{
    KillTimer, PostMessageW, RegisterWindowMessageW, SetTimer, WM_DPICHANGED, WM_LBUTTONDOWN,
    WM_MBUTTONDOWN, WM_MOVE, WM_NCDESTROY, WM_NCLBUTTONDOWN, WM_NCRBUTTONDOWN, WM_RBUTTONDOWN,
    WM_TIMER, WM_XBUTTONDOWN,
};
use windows::core::w;

use super::super::link::PageLink;
use super::super::windows_rules::pixels;
use super::folder::DataFolder;

/// Time left to the component to show our page; the slowest first opening
/// measured took 9.5 s (T202). The page then watches YouTube itself.
pub(super) const SHOWN_WITHIN_MS: u32 = 30_000;

/// The web view, once started.
#[derive(Clone)]
pub(super) struct Browser {
    pub(super) controller: ICoreWebView2Controller,
    pub(super) web: ICoreWebView2,
}

/// How far the player is.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Life {
    /// Our page has not spoken yet.
    Starting,
    /// It did.
    Answered,
    /// Broke down: kept in the window, says nothing more.
    Lost,
    /// No longer wanted: says nothing more either.
    Dropped,
}

/// A player and its window. Shared by the [`SystemPlayer`] and by the window,
/// which lets go of it once the player is closed; the calls of the web view
/// only hold it weakly.
///
/// [`SystemPlayer`]: super::SystemPlayer
pub(super) struct Stage {
    /// GPUI's window.
    client: HWND,
    /// Ourselves as the window has us, with a count of its own; null once it
    /// has let go of us.
    held: Cell<*const Self>,
    link: PageLink,
    /// Opens a link already judged in the browser of the person.
    browse: Box<dyn Fn(&str)>,
    /// Our own message, unlike any other of the window.
    message: u32,
    /// One is on its way.
    posted: Cell<bool>,
    frame: Cell<Option<PlayerFrame>>,
    shown: Cell<bool>,
    /// The player has the keyboard.
    typed_in: Cell<bool>,
    life: Cell<Life>,
    browser: RefCell<Option<Browser>>,
    folder: RefCell<Option<Rc<DataFolder>>>,
}

impl Stage {
    /// Sets the stage in this window, empty; `None` if the window refuses:
    /// gone, or of another thread.
    pub(super) fn set(
        client: HWND,
        link: PageLink,
        browse: Box<dyn Fn(&str)>,
        folder: Rc<DataFolder>,
    ) -> Option<Rc<Self>> {
        // SAFETY: a constant name; the same number for the whole session.
        let message = unsafe { RegisterWindowMessageW(w!("DisvoicePlayerStage")) };
        let stage = Rc::new(Self {
            client,
            held: Cell::new(std::ptr::null()),
            link,
            browse,
            message,
            posted: Cell::new(false),
            frame: Cell::new(None),
            shown: Cell::new(false),
            typed_in: Cell::new(false),
            life: Cell::new(Life::Starting),
            browser: RefCell::new(None),
            folder: RefCell::new(Some(folder)),
        });
        let held = Rc::into_raw(Rc::clone(&stage));
        // SAFETY: the window is refused if it is gone or of another thread.
        // The pointer owns a count of the stage, given back by `close` alone,
        // once the window no longer has it; or just below, if never taken.
        unsafe {
            if !SetWindowSubclass(client, Some(watch), stage.id(), held as usize).as_bool() {
                drop(Rc::from_raw(held));
                return None;
            }
            stage.held.set(held);
            SetTimer(Some(client), stage.id(), SHOWN_WITHIN_MS, None);
        }
        Some(stage)
    }

    /// Number of this player among those of the window: its address.
    fn id(&self) -> usize {
        std::ptr::from_ref(self) as usize
    }

    pub(super) fn window(&self) -> HWND {
        self.client
    }

    pub(super) fn link(&self) -> &PageLink {
        &self.link
    }

    /// Is the player still wanted?
    pub(super) fn is_live(&self) -> bool {
        matches!(self.life.get(), Life::Starting | Life::Answered)
    }

    /// Our page is there: it now watches the rest itself.
    pub(super) fn page_answered(&self) {
        if self.life.get() == Life::Starting {
            self.life.set(Life::Answered);
            self.stop_waiting();
        }
    }

    /// The player cannot go on; said once.
    pub(super) fn lost(&self, why: &str) {
        if self.is_live() {
            self.life.set(Life::Lost);
            self.link.lost(why);
        }
    }

    pub(super) fn browse(&self, address: &str) {
        (self.browse)(address);
    }

    /// The web view, if it is there. A copy: a call to it may bring us
    /// another message of the window.
    pub(super) fn browser(&self) -> Option<Browser> {
        self.browser.borrow().clone()
    }

    pub(super) fn seat(&self, browser: Browser) {
        *self.browser.borrow_mut() = Some(browser);
        self.lay();
    }

    pub(super) fn set_typed_in(&self, typed_in: bool) {
        self.typed_in.set(typed_in);
    }

    /// Lays the player here, soon.
    pub(super) fn place(&self, frame: PlayerFrame) {
        self.frame.set(Some(frame));
        self.post();
    }

    /// Shows it or takes it off the screen, soon.
    pub(super) fn show(&self, shown: bool) {
        self.shown.set(shown);
        self.post();
    }

    /// Ends the player, soon; it says nothing more from now on.
    pub(super) fn drop_player(&self) {
        self.life.set(Life::Dropped);
        // Whatever is on its way does both.
        if !self.post() {
            self.close();
        }
    }

    /// Asks the loop to come back to us; `false` if the window is gone.
    fn post(&self) -> bool {
        if self.posted.get() {
            return true;
        }
        // SAFETY: posts numbers to a window; refused if it is gone.
        let posted = unsafe {
            PostMessageW(
                Some(self.client),
                self.message,
                WPARAM(self.id()),
                LPARAM(0),
            )
        };
        self.posted.set(posted.is_ok());
        posted.is_ok()
    }

    /// A message of the window, before GPUI. Is it ours alone?
    fn receive(&self, message: u32, wparam: WPARAM) -> bool {
        let ours = wparam.0 == self.id();
        match message {
            _ if message == self.message && ours => {
                self.posted.set(false);
                if self.life.get() == Life::Dropped {
                    self.close();
                } else {
                    self.lay();
                }
                return true;
            }
            WM_TIMER if ours => {
                self.stop_waiting();
                if self.life.get() == Life::Starting {
                    self.lost("the component did not start in time");
                }
                return true;
            }
            // Its menus and its boxes follow the window.
            WM_MOVE => {
                if let Some(browser) = self.browser() {
                    // SAFETY: plain call, on the thread of the web view.
                    let _ = unsafe { browser.controller.NotifyParentWindowPositionChanged() };
                }
            }
            // The place, unchanged in points, may not be given again.
            WM_DPICHANGED => {
                self.post();
            }
            // Those of the player never come here.
            WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_XBUTTONDOWN
            | WM_NCLBUTTONDOWN | WM_NCRBUTTONDOWN => self.take_keyboard(),
            WM_NCDESTROY => self.close(),
            _ => {}
        }
        false
    }

    /// Gives the keyboard back to GPUI's window, if anyone else has it.
    fn take_keyboard(&self) {
        // SAFETY: reads, then sets, the focus of this thread, from its loop.
        unsafe {
            if GetFocus() != self.client {
                let _ = SetFocus(Some(self.client));
            }
        }
    }

    fn lay(&self) {
        let Some(Browser { controller, .. }) = self.browser() else {
            return;
        };
        let shown = self.shown.get();
        if !shown && self.typed_in.get() {
            self.take_keyboard();
        }
        // SAFETY: a read that accepts any window; 0 if it is gone.
        let dpi = unsafe { GetDpiForWindow(self.client) };
        let place = self.frame.get().and_then(|frame| pixels(frame, dpi));
        if let Some(place) = place {
            let place = RECT {
                left: place.left,
                top: place.top,
                right: place.right,
                bottom: place.bottom,
            };
            // SAFETY: plain call on the thread of the web view, with a
            // rectangle of ours.
            if let Err(error) = unsafe { controller.SetBounds(place) } {
                tracing::debug!("player not laid: {error}");
            }
        }
        // Whatever became of its place: a player to hide is hidden (F533).
        // SAFETY: plain call on the thread of the web view.
        if let Err(error) = unsafe { controller.SetIsVisible(shown && place.is_some()) } {
            tracing::warn!("player neither shown nor hidden: {error}");
        }
    }

    fn stop_waiting(&self) {
        // SAFETY: a timer of ours; nothing if it is no longer there.
        let _ = unsafe { KillTimer(Some(self.client), self.id()) };
    }

    /// Frees the web view and lets go of the window; the folder goes with the
    /// last call under way. Nothing the second time.
    fn close(&self) {
        self.life.set(Life::Dropped);
        self.stop_waiting();
        if self.typed_in.replace(false) {
            self.take_keyboard();
        }
        let browser = self.browser.take();
        if let Some(Browser { controller, .. }) = browser {
            // SAFETY: on the thread of the web view; it calls us no more.
            let _ = unsafe { controller.Close() };
        }
        drop(self.folder.take());
        let held = self.held.replace(std::ptr::null());
        if held.is_null() {
            return;
        }
        // SAFETY: the pointer given by `set`, taken once. The window calls us
        // no more, then its count is given back; if it kept us in spite of
        // all, the count stays, and we with it. Our callers hold a count of
        // their own, so `self` lives on.
        unsafe {
            if RemoveWindowSubclass(self.client, Some(watch), self.id()).as_bool() {
                Rc::decrement_strong_count(held);
            }
        }
    }
}

/// Messages of GPUI's window, before GPUI.
unsafe extern "system" fn watch(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _: usize,
    held: usize,
) -> LRESULT {
    let held = held as *const Stage;
    // SAFETY: the pointer given by `set`, alive as long as the window has it,
    // hence at this call; the count taken here keeps the stage to its end,
    // even if the message closes it. All on the thread of the window.
    let stage = unsafe {
        Rc::increment_strong_count(held);
        Rc::from_raw(held)
    };
    if stage.receive(message, wparam) {
        return LRESULT(0);
    }
    // SAFETY: the message as received, passed on to GPUI.
    unsafe { DefSubclassProc(window, message, wparam, lparam) }
}
