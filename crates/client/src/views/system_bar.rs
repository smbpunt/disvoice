//! Title bar the system draws over the separate windows: dark with a dark
//! theme (F490), as the system draws it otherwise. That of the main window is
//! drawn by the client (F228).

use std::rc::Rc;

use disvoice_platform::window::SystemWindow;
use gpui::{App, AppContext as _, Context, Entity, Subscription, Window, WindowAppearance};

use crate::theme::{self, ActiveTheme};

/// Keeps the title bar of a window in line with the theme as long as it lives.
pub(super) struct SystemBar {
    window: Option<Rc<SystemWindow>>,
    _theme: Subscription,
    _system: Subscription,
}

impl SystemBar {
    pub(super) fn new(window: &mut Window, cx: &mut App) -> Entity<Self> {
        cx.new(|cx| {
            let bar = Self {
                window: SystemWindow::of(window).map(Rc::new),
                _theme: cx.observe_global::<ActiveTheme>(|_, cx| Self::follow(cx)),
                // Under Windows, GPUI gives the title bar the appearance of
                // the system each time that one changes.
                _system: cx.observe_window_appearance(window, |_, _, cx| Self::follow(cx)),
            };
            Self::follow(cx);
            bar
        })
    }

    /// Outside this update, as [`SystemWindow::set_dark_frame`] asks.
    fn follow(cx: &mut Context<Self>) {
        cx.spawn(async move |bar, cx| {
            let asked = bar.read_with(cx, |bar, cx| (bar.window.clone(), dark(cx)));
            if let Ok((Some(window), dark)) = asked {
                window.set_dark_frame(dark);
            }
        })
        .detach();
    }
}

/// Is a dark title bar to be asked for? Under Windows, one that follows the
/// system has to be told what the system wants.
fn dark(cx: &App) -> bool {
    let system = match cx.window_appearance() {
        WindowAppearance::Dark | WindowAppearance::VibrantDark => true,
        WindowAppearance::Light | WindowAppearance::VibrantLight => false,
    };
    theme::current(cx).dark || (cfg!(target_os = "windows") && system)
}
