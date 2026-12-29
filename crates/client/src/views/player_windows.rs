//! The windows of the YouTube player outside the main one (F535), opened and
//! closed for its layer ([`super::player_layer`]), which follows the model:
//! the separate one and the one that fills a screen. Both show the same page
//! ([`super::player_window`]). What the system shows of them is read with the
//! other windows ([`super::open_windows`]).

use std::cell::{Ref, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use disvoice_client_core::app::{PlayerWindowView, WindowOf};
use disvoice_client_core::player::{PlayerFrame, PlayerWindow};
use disvoice_platform::window::SystemWindow;
use gpui::{App, DisplayId, WeakEntity, Window, WindowHandle, WindowOptions, size};

use super::open_windows::screen;
use super::player_layer::PlayerLayer;
use super::player_window::PlayerPage;
use super::{share_window, viewer_window};
use crate::intents::Intents;
use crate::theme;

/// The same windows for the system, shared with what reads them all.
#[derive(Clone, Default)]
pub(crate) struct PlayerSystems(Rc<RefCell<Systems>>);

#[derive(Default)]
struct Systems {
    open: Vec<(WindowOf, SystemWindow)>,
    /// Closed since the last reading.
    closed: Vec<WindowOf>,
    /// Where the fullscreen lays the video: beside it is the bar (F528).
    fullscreen: Option<PlayerFrame>,
}

impl PlayerSystems {
    pub(super) fn open(&self) -> Ref<'_, [(WindowOf, SystemWindow)]> {
        Ref::map(self.0.borrow(), |systems| &*systems.open)
    }

    pub(super) fn take_closed(&self) -> Vec<WindowOf> {
        std::mem::take(&mut self.0.borrow_mut().closed)
    }

    pub(super) fn in_fullscreen(&self) -> Option<PlayerFrame> {
        self.0.borrow().fullscreen
    }

    fn add(&self, window: WindowOf, system: SystemWindow) {
        self.0.borrow_mut().open.push((window, system));
    }

    fn remove(&self, window: WindowOf) {
        let mut systems = self.0.borrow_mut();
        systems.open.retain(|(open, _)| *open != window);
        systems.closed.push(window);
    }
}

/// The open ones.
pub(crate) struct PlayerWindows {
    open: HashMap<PlayerWindow, WindowHandle<PlayerPage>>,
    systems: PlayerSystems,
    intents: Intents,
    layer: WeakEntity<PlayerLayer>,
}

impl PlayerWindows {
    /// None yet; `layer` learns where each lays the player.
    pub(crate) fn new(
        systems: PlayerSystems,
        intents: Intents,
        layer: WeakEntity<PlayerLayer>,
    ) -> Self {
        Self {
            open: HashMap::new(),
            systems,
            intents,
            layer,
        }
    }

    pub(super) fn intents(&self) -> &Intents {
        &self.intents
    }

    /// Where this window now lays the video.
    pub(super) fn laid(&self, at: PlayerWindow, video: Option<PlayerFrame>) {
        if at == PlayerWindow::Fullscreen {
            self.systems.0.borrow_mut().fullscreen = video;
        }
    }

    pub(super) fn is_open(&self, at: PlayerWindow) -> bool {
        self.open.contains_key(&at)
    }

    /// Runs `act` with this window, `main` being the main one; with `None` if
    /// it is not open.
    pub(super) fn with(
        &self,
        at: PlayerWindow,
        main: &Window,
        cx: &mut App,
        act: impl FnOnce(Option<&Window>),
    ) {
        if at == PlayerWindow::Main {
            return act(Some(main));
        }
        let mut act = Some(act);
        if let Some(handle) = self.open.get(&at) {
            let _ = handle.update(cx, |_, window, _| {
                if let Some(act) = act.take() {
                    act(Some(window));
                }
            });
        }
        if let Some(act) = act {
            act(None);
        }
    }

    /// Before the others, and on screen again if it was minimized. The main one
    /// is where this is asked from.
    pub(super) fn front(&self, at: PlayerWindow, cx: &mut App) {
        if let Some(handle) = self.open.get(&at)
            && let Err(error) = handle.update(cx, |_, window, _| window.activate_window())
        {
            tracing::debug!("window of the video not brought to the front: {error}");
        }
    }

    /// New state for an open window, or opens it; `false` if the system
    /// refuses it.
    pub(super) fn follow(
        &mut self,
        at: PlayerWindow,
        view: &PlayerWindowView,
        main: &Window,
        cx: &mut App,
    ) -> bool {
        if let Some(handle) = self.open.get(&at) {
            let updated = handle.update(cx, |page, window, cx| page.set(view, window, cx));
            return updated.is_ok();
        }
        let options = match at {
            PlayerWindow::Fullscreen => {
                let display = self.display(main, cx);
                viewer_window::fullscreen_options(&view.title, display, cx)
            }
            PlayerWindow::Separate | PlayerWindow::Main => separate_options(view, cx),
        };
        let page = (view.clone(), self.intents.clone(), self.layer.clone());
        let opened = cx.open_window(options, move |window, cx| {
            PlayerPage::open(at, page, window, cx)
        });
        let Some(handle) = viewer_window::shown(opened, remove, cx) else {
            return false;
        };
        let system = handle.update(cx, |_, window, _| SystemWindow::of(window));
        if let (Some(window), Some(system)) = (followed(at), system.ok().flatten()) {
            self.systems.add(window, system);
        }
        self.open.insert(at, handle);
        true
    }

    /// Closes a window; its player is already freed.
    pub(super) fn close(&mut self, at: PlayerWindow, cx: &mut App) {
        self.laid(at, None);
        if let Some(handle) = self.open.remove(&at) {
            if let Some(window) = followed(at) {
                self.systems.remove(window);
            }
            remove(handle, cx);
        }
    }

    /// Screen where the video is: that of its separate window, or of the main
    /// one (F464).
    fn display(&self, main: &Window, cx: &mut App) -> Option<DisplayId> {
        match self.open.get(&PlayerWindow::Separate) {
            Some(handle) => {
                let display = handle.update(cx, |_, window, cx| screen(window, cx));
                display.ok().flatten()
            }
            None => screen(main, cx),
        }
    }
}

/// Its name for what follows the windows; the main one is not opened here.
fn followed(at: PlayerWindow) -> Option<WindowOf> {
    match at {
        PlayerWindow::Main => None,
        PlayerWindow::Separate => Some(WindowOf::PlayerSeparate),
        PlayerWindow::Fullscreen => Some(WindowOf::PlayerFullscreen),
    }
}

fn separate_options(view: &PlayerWindowView, cx: &App) -> WindowOptions {
    let (width, height) = theme::current(cx).size.player_window_min;
    WindowOptions {
        window_min_size: Some(size(width, height)),
        ..share_window::separate_options(&view.title, view.kept.as_ref(), &[], cx)
    }
}

fn remove(handle: WindowHandle<PlayerPage>, cx: &mut App) {
    let removed = handle.update(cx, |_, window, _| window.remove_window());
    if removed.is_err() {
        tracing::debug!("window of the video already closed");
    }
}
