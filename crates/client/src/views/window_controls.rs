//! Window buttons and gestures of the main window, whose top row stands in
//! for the title bar (F228). Each platform has its own:
//!
//! - macOS: transparent title bar; the system buttons stay, at the top
//!   left, inside the system's title bar strip (28 pt), with room left for
//!   them (except in full screen, where they disappear). A press on the
//!   row starts the system's window move (`disvoice-platform`); a double
//!   click does what the system setting says (zoom or minimise).
//! - Windows: minimise, maximise or restore, and close, drawn at the top
//!   right corner of the row, at the size of the system's (46 × 32 at
//!   100 %, F264); the row is the system's drag area, which also handles
//!   the double click (GPUI window control areas).
//! - Other platforms: the native title bar stays.
//!
//! Each platform gives the same constants and four functions: `DRAWN` (the
//! client draws the title bar), `REPLAYED` (GPUI may replay what carries the
//! gestures and the buttons), `titlebar` (window options),
//! `leading_space` (room left on the left), `buttons` (buttons drawn on
//! the right) and `window_gestures` (drag and double click). The row, and
//! the strip that stands for it over a modal, block the mouse
//! (`occlude`): the root under them must not take the press (it takes the
//! focus and stops the event, so Windows would never get its drag). The
//! screen-share windows keep their native title bar.

pub(crate) use platform::{DRAWN, REPLAYED, buttons, leading_space, titlebar, window_gestures};

#[cfg(target_os = "macos")]
mod platform {
    use gpui::{
        Div, InteractiveElement as _, MouseButton, Stateful, StatefulInteractiveElement as _,
        Styled as _, TitlebarOptions, Window, div,
    };

    use disvoice_platform::window::WindowDrag;

    use crate::theme::Theme;

    /// The client draws the title bar.
    pub(crate) const DRAWN: bool = true;

    /// The gestures are mouse listeners, which a replayed view keeps.
    pub(crate) const REPLAYED: bool = true;

    /// Transparent title bar, system buttons inside its strip.
    pub(crate) fn titlebar(t: &Theme) -> Option<TitlebarOptions> {
        Some(TitlebarOptions {
            appears_transparent: true,
            traffic_light_position: Some(t.title_bar.traffic_lights),
            ..TitlebarOptions::default()
        })
    }

    /// Nothing clickable under the system buttons; in full screen they
    /// disappear, and so does their room.
    pub(crate) fn leading_space(window: &Window, t: &Theme) -> Option<Div> {
        (!window.is_fullscreen()).then(|| div().flex_none().w(t.title_bar.traffic_lights_width))
    }

    /// The buttons are the system's.
    pub(crate) fn buttons(_: &Window, _: &Theme) -> Option<Div> {
        None
    }

    /// A press on the row moves the window (GPUI 0.2.2 cannot, the
    /// system does it); not the second press of a double click, which
    /// does the action of the system setting. The move starts in a
    /// foreground task, run later from the main queue: never while the
    /// app is borrowed by the event dispatch (see `disvoice-platform`).
    pub(crate) fn window_gestures(row: Stateful<Div>) -> Stateful<Div> {
        row.occlude()
            .on_mouse_down(MouseButton::Left, |event, _, cx| {
                if event.click_count >= 2 {
                    return;
                }
                if let Some(drag) = WindowDrag::capture() {
                    cx.foreground_executor()
                        .spawn(async move { drag.perform() })
                        .detach();
                }
            })
            .on_click(|event, window, _| {
                if event.click_count() == 2 {
                    window.titlebar_double_click();
                }
            })
    }
}

#[cfg(target_os = "windows")]
mod platform {
    use gpui::{
        Div, InteractiveElement as _, ParentElement as _, Stateful, Styled as _, TitlebarOptions,
        Window, WindowControlArea, div, svg,
    };

    use crate::icons;
    use crate::theme::{CaptionButton, Theme, caption_hover};

    /// The client draws the title bar.
    pub(crate) const DRAWN: bool = true;

    /// The gestures are GPUI window control areas, which GPUI 0.2.2 forgets
    /// when it replays the view that has them (`Window::reuse_prepaint`): the
    /// row would no longer drag, nor its buttons act.
    pub(crate) const REPLAYED: bool = false;

    /// No system title bar: the client draws its own.
    pub(crate) fn titlebar(_: &Theme) -> Option<TitlebarOptions> {
        Some(TitlebarOptions {
            appears_transparent: true,
            ..TitlebarOptions::default()
        })
    }

    /// Nothing on the left: the buttons are on the right.
    pub(crate) fn leading_space(_: &Window, _: &Theme) -> Option<Div> {
        None
    }

    /// Minimise, maximise or restore, close, flush with the top right
    /// corner, at the height of the system's (F264): under them, the
    /// rest of the row still moves the window.
    pub(crate) fn buttons(window: &Window, t: &Theme) -> Option<Div> {
        let maximize = if window.is_maximized() {
            CaptionButton::Restore
        } else {
            CaptionButton::Maximize
        };
        Some(
            div()
                .flex()
                .flex_none()
                .items_start()
                .child(button(CaptionButton::Minimize, t))
                .child(button(maximize, t))
                .child(button(CaptionButton::Close, t)),
        )
    }

    /// A window button: the system performs its action. It blocks the
    /// mouse, so that the row's drag area does not come before it; « close »
    /// turns red on hover, its cross white.
    fn button(kind: CaptionButton, t: &Theme) -> Div {
        let size = t.title_bar.caption_buttons;
        let (background, ink) = caption_hover(kind, &t.color);
        let (area, icon, group) = match kind {
            CaptionButton::Minimize => (
                WindowControlArea::Min,
                icons::WINDOW_MINIMIZE,
                "caption-minimize",
            ),
            CaptionButton::Maximize => (
                WindowControlArea::Max,
                icons::WINDOW_MAXIMIZE,
                "caption-maximize",
            ),
            CaptionButton::Restore => (
                WindowControlArea::Max,
                icons::WINDOW_RESTORE,
                "caption-maximize",
            ),
            CaptionButton::Close => (
                WindowControlArea::Close,
                icons::WINDOW_CLOSE,
                "caption-close",
            ),
        };
        div()
            .group(group)
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .w(size.width)
            .h(size.height)
            .occlude()
            .window_control_area(area)
            .hover(move |style| style.bg(background))
            .child(
                svg()
                    .path(icon)
                    .size(kind.icon_side())
                    .text_color(t.color.text)
                    .group_hover(group, move |style| style.text_color(ink)),
            )
    }

    /// The whole row moves the window; the double click maximises it (the
    /// system handles it). Its children are tested before it, so those
    /// that block the mouse (field, tabs, buttons) stay clickable.
    pub(crate) fn window_gestures(row: Stateful<Div>) -> Stateful<Div> {
        row.occlude().window_control_area(WindowControlArea::Drag)
    }
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
mod platform {
    use gpui::{Div, Stateful, TitlebarOptions, Window, WindowOptions};

    use crate::theme::Theme;

    /// The system draws the title bar.
    pub(crate) const DRAWN: bool = false;

    /// Nothing of the client's there.
    pub(crate) const REPLAYED: bool = true;

    /// The native title bar stays.
    pub(crate) fn titlebar(_: &Theme) -> Option<TitlebarOptions> {
        WindowOptions::default().titlebar
    }

    /// Nothing on the left: the native bar carries the buttons.
    pub(crate) fn leading_space(_: &Window, _: &Theme) -> Option<Div> {
        None
    }

    /// Nothing on the right: the native bar carries the buttons.
    pub(crate) fn buttons(_: &Window, _: &Theme) -> Option<Div> {
        None
    }

    /// The native bar moves the window.
    pub(crate) fn window_gestures(row: Stateful<Div>) -> Stateful<Div> {
        row
    }
}
