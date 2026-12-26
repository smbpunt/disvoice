//! The player on Windows: WebView2, child of GPUI's window, alone in its own
//! rectangle (T202).
//!
//! - [`start`]: finds the component and starts it, in private mode.
//! - [`guard`], [`openings`], [`hearing`]: all it asks is refused but our page
//!   and the player of YouTube; what it says is read there.
//! - [`stage`]: its place in the window, the keyboard, its end.
//! - [`folder`]: the folder it cannot do without, removed at its end.
//!
//! WebView2 is part of Windows 11, and of nearly every Windows 10; it can be
//! missing (F538). Everything runs on the thread of the interface, whose loop
//! carries the answers of the component: [`SystemPlayerHost::open`] returns at
//! once, and until [`PlayerEvent::Ready`] the player is loading, up to ten
//! seconds the first time.
//!
//! [`PlayerEvent::Ready`]: disvoice_client_core::player::PlayerEvent::Ready

mod folder;
mod guard;
mod hearing;
mod openings;
mod stage;
mod start;
#[cfg(test)]
mod tests;

use std::ffi::c_void;
use std::path::Path;
use std::rc::Rc;

use disvoice_client_core::player::{
    PlayerControls, PlayerError, PlayerEvents, PlayerFrame, PlayerHost, PlayerOrder, PlayerSetup,
    PlayerShown, PlayerSurface,
};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{
    COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx, CoUninitialize,
};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{HSTRING, w};

use super::link::PageLink;
use super::script;
use folder::DataFolder;
use stage::Stage;
use start::Component;

/// Read by GPUI when it starts. Its usual way of drawing lies over every child
/// window, the player included.
const PLAIN_DRAWING: &str = "GPUI_DISABLE_DIRECT_COMPOSITION";

pub(super) fn prepare() {
    // SAFETY: on Windows, the environment may be written at any time: the
    // system guards it, and gives copies of it.
    unsafe { std::env::set_var(PLAIN_DRAWING, "1") };
    folder::remove_abandoned_later();
}

/// The web component of Windows.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemPlayerHost;

/// A player, laid in its window until it is dropped.
pub struct SystemPlayer {
    stage: Rc<Stage>,
}

impl PlayerHost for SystemPlayerHost {
    type Window = dyn HasWindowHandle;
    type Player = SystemPlayer;

    fn support(&self) -> Result<(), PlayerError> {
        Component::of_the_system().check()
    }

    fn open(
        &self,
        window: &Self::Window,
        setup: &PlayerSetup,
        events: PlayerEvents,
    ) -> Result<SystemPlayer, PlayerError> {
        let link = PageLink::new(setup, events);
        let component = Component::of_the_system();
        open(&component, &folder::root(), window, link, Box::new(browse))
    }
}

/// Opens this component, its folder under this root, in this window.
fn open(
    component: &Component,
    root: &Path,
    window: &dyn HasWindowHandle,
    link: PageLink,
    browse: Box<dyn Fn(&str)>,
) -> Result<SystemPlayer, PlayerError> {
    component.check()?;
    let failed = |why: String| PlayerError::Failed(why);
    let window = window_of(window).ok_or_else(|| failed("no window".to_owned()))?;
    let folder = DataFolder::create(root);
    let folder = Rc::new(folder.map_err(|error| failed(format!("no data folder: {error}")))?);
    let stage = Stage::set(window, link, browse, Rc::clone(&folder));
    let stage = stage.ok_or_else(|| failed("refused by the window".to_owned()))?;
    // Dropped if the start fails, which leaves the window as it was.
    let player = SystemPlayer { stage };
    component.start(&player.stage, &folder)?;
    Ok(player)
}

/// The window GPUI draws into.
fn window_of(window: &dyn HasWindowHandle) -> Option<HWND> {
    match window.window_handle().ok()?.as_raw() {
        RawWindowHandle::Win32(handle) => Some(HWND(handle.hwnd.get() as *mut c_void)),
        _ => None,
    }
}

/// Opens an address already judged in the browser of the person, on a thread
/// of its own: Windows may take its time.
fn browse(address: &str) {
    let address = HSTRING::from(address);
    let started = std::thread::Builder::new()
        .name("disvoice-player-link".into())
        .spawn(move || {
            // SAFETY: the shell asks for an apartment, entered and left on this
            // thread alone; the texts end with 0 and live through the call.
            let answer = unsafe {
                let entered =
                    CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
                let answer = ShellExecuteW(None, w!("open"), &address, None, None, SW_SHOWNORMAL);
                if entered.is_ok() {
                    CoUninitialize();
                }
                answer
            };
            // An old convention: up to 32, an error.
            if answer.0 as usize <= 32 {
                tracing::warn!("page of the player: the browser did not open");
            }
        });
    if let Err(error) = started {
        tracing::warn!("page of the player: the browser did not open: {error}");
    }
}

impl PlayerControls for SystemPlayer {
    fn order(&mut self, order: PlayerOrder) {
        if let Some(browser) = self.stage.browser() {
            guard::run(&browser.web, &script::order(order));
        }
    }
}

impl PlayerSurface for SystemPlayer {
    fn place(&mut self, frame: PlayerFrame) {
        self.stage.place(frame);
    }

    fn show(&mut self, shown: PlayerShown) {
        self.stage.show(shown == PlayerShown::Shown);
    }
}

impl Drop for SystemPlayer {
    /// The web view goes at the next turn of the loop, its processes a second
    /// or two later, then its folder.
    fn drop(&mut self) {
        self.stage.drop_player();
    }
}
