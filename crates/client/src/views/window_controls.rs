//! Window buttons and gestures of the main window, whose top row stands in
//! for the title bar (F228). Each platform has its own:
//!
//! - macOS: transparent title bar; the system buttons stay, at the top
//!   left, inside the system's title bar strip (28 pt), with room left for
//!   them (except in full screen, where they disappear). A press on the
//!   row starts the system's window move (`disvoice-platform`); a double
//!   click does what the system setting says (zoom or minimise).
//! - Windows: minimise, maximise or restore, and close, drawn on the right
//!   of the row; the row is the system's drag area, which also handles the
//!   double click (GPUI window control areas).
//! - Other platforms: the native title bar stays.
//!
//! Each platform gives the same constant and four functions: `DRAWN` (the
//! client draws the title bar), `titlebar` (window options),
//! `leading_space` (room left on the left), `buttons` (buttons drawn on
//! the right) and `window_gestures` (drag and double click). The row, and
//! the strip that stands for it over a modal, block the mouse
//! (`occlude`): the root under them must not take the press (it takes the
//! focus and stops the event, so Windows would never get its drag). The
//! screen-share windows keep their native title bar.

pub(crate) use platform::{DRAWN, buttons, leading_space, titlebar, window_gestures};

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
    use crate::theme::Theme;

    /// The client draws the title bar.
    pub(crate) const DRAWN: bool = true;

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
    /// corner.
    pub(crate) fn buttons(window: &Window, t: &Theme) -> Option<Div> {
        let maximize = if window.is_maximized() {
            icons::WINDOW_RESTORE
        } else {
            icons::WINDOW_MAXIMIZE
        };
        Some(
            div()
                .flex()
                .flex_none()
                .child(button(WindowControlArea::Min, icons::WINDOW_MINIMIZE, t))
                .child(button(WindowControlArea::Max, maximize, t))
                .child(button(WindowControlArea::Close, icons::WINDOW_CLOSE, t)),
        )
    }

    /// A window button: the system performs its action. It blocks the
    /// mouse, so that the row's drag area does not come before it; « close »
    /// turns red on hover.
    fn button(area: WindowControlArea, icon: &'static str, t: &Theme) -> Div {
        let hover = match area {
            WindowControlArea::Close => t.color.danger,
            WindowControlArea::Min | WindowControlArea::Max | WindowControlArea::Drag => {
                t.color.hover
            }
        };
        div()
            .flex()
            .items_center()
            .justify_center()
            .w(t.title_bar.caption_button_width)
            .occlude()
            .window_control_area(area)
            .hover(move |style| style.bg(hover))
            .child(
                svg()
                    .path(icon)
                    .size(t.size.icon_sm)
                    .text_color(t.color.text),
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
