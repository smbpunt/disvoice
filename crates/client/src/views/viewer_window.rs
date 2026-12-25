//! Watched video in full screen (F120), in its own window: the
//! main window keeps chat and channels, without redrawing them. Escape, or
//! the closing of the window by the system, hands control back to the call view
//! or to the share window; so does the model when the system takes it out of
//! full screen (green button of macOS).

use disvoice_client_core::app::{Intent, VideoId, VideoIntent, ViewerView};
use disvoice_client_core::i18n::{Lang, ViewerLabel};
use gpui::{
    App, AppContext as _, Bounds, Context, DisplayId, Entity, FocusHandle, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, Styled as _, Subscription, Window, WindowBounds,
    WindowHandle, WindowOptions, div, px, size,
};

use super::video::{VideoSurface, Videos};
use super::widgets::caption;
use crate::intents::Intents;
use crate::keys::Cancel;
use crate::theme;

/// Size of the window when the system gives no screen.
const FALLBACK_SIZE: (f32, f32) = (1280., 720.);

/// Content of the full-screen window.
pub(crate) struct FullscreenViewer {
    video: VideoId,
    surface: Entity<VideoSurface>,
    intents: Intents,
    focus: FocusHandle,
    /// Displayed language, followed as soon as it changes (F186).
    lang: Lang,
    /// Logs each placement of the window, full screen or not (F265).
    _placed: Subscription,
}

impl FullscreenViewer {
    /// New state of its video: displayed language of the texts and title.
    fn set(&mut self, viewer: &ViewerView, window: &mut Window, cx: &mut Context<Self>) {
        self.surface
            .update(cx, |surface, cx| surface.follow(viewer, cx));
        if viewer.lang != self.lang {
            self.lang = viewer.lang;
            window.set_window_title(&viewer.title);
            cx.notify();
        }
    }
}

impl FullscreenViewer {
    fn new(
        viewer: &ViewerView,
        videos: &Videos,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let surface = cx.new(|cx| VideoSurface::new(viewer, videos, window, cx));
        let focus = cx.focus_handle();
        window.focus(&focus);
        let (closing, video) = (videos.intents.clone(), viewer.video);
        window.on_window_should_close(cx, move |_, _| {
            tracing::info!("full-screen window closed by the system");
            closing.send(exit(video));
            true
        });
        let placed = cx.observe_window_bounds(window, |_, window, _| {
            tracing::info!(
                fullscreen = window.is_fullscreen(),
                bounds = ?window.bounds(),
                "full-screen window placed"
            );
        });
        Self {
            video,
            surface,
            intents: videos.intents.clone(),
            focus,
            lang: viewer.lang,
            _placed: placed,
        }
    }
}

fn exit(video: VideoId) -> Intent {
    Intent::Video(VideoIntent::ExitFullscreen(video))
}

/// Opens the full-screen window on the given screen (that where the
/// video is, F464), otherwise on the main screen; `None` if the system
/// refuses it or it cannot be shown (logged; the model then goes back to
/// where it came from). Each step is logged, for the trials on Windows.
pub(crate) fn open(
    viewer: &ViewerView,
    videos: &Videos,
    display: Option<DisplayId>,
    cx: &mut App,
) -> Option<WindowHandle<FullscreenViewer>> {
    let screen = display
        .and_then(|id| cx.find_display(id))
        .or_else(|| cx.primary_display());
    let bounds = screen
        .as_ref()
        .map(|screen| screen.bounds())
        .unwrap_or_else(|| {
            Bounds::centered(None, size(px(FALLBACK_SIZE.0), px(FALLBACK_SIZE.1)), cx)
        });
    let asked = display;
    tracing::info!(
        ?asked,
        screen = ?screen.as_ref().map(|screen| screen.id()),
        ?bounds,
        "full-screen window requested"
    );
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Fullscreen(bounds)),
        show: SHOWN_AT_OPENING,
        display_id: screen.map(|screen| screen.id()),
        titlebar: Some(gpui::TitlebarOptions {
            title: Some(viewer.title.clone().into()),
            ..gpui::TitlebarOptions::default()
        }),
        ..WindowOptions::default()
    };
    let opened = cx.open_window(options, |window, cx| {
        cx.new(|cx| FullscreenViewer::new(viewer, videos, window, cx))
    });
    let handle = match opened {
        Ok(handle) => handle,
        Err(error) => {
            tracing::warn!("full-screen window refused: {error:#}");
            return None;
        }
    };
    tracing::info!("full-screen window opened");
    match show_hidden(handle, cx) {
        Ok(()) => Some(handle),
        Err(error) => {
            tracing::warn!("full-screen window not shown: {error:#}");
            close(handle, cx);
            None
        }
    }
}

/// Windows (F265, RS7: "Plein écran" had no effect; cause not seen, no
/// Windows machine here). GPUI 0.2.2 enters full screen by the same
/// function whether the window opens shown or hidden; what changes here is
/// what surrounds it. Opened hidden, the request is kept and applied when
/// the window is activated, after it is placed on its screen; the
/// activation also brings the window in front and gives it the keyboard
/// (Escape). The window therefore opens hidden there, and [`show_hidden`]
/// activates it. This only fixes RS7 if the window was opening behind the
/// main one or without the keyboard; the logs of [`open`] and of the
/// window's bounds tell, on Windows, where it stops. Elsewhere, shown at
/// once: macOS enters its own full screen.
#[cfg(target_os = "windows")]
const SHOWN_AT_OPENING: bool = false;
#[cfg(not(target_os = "windows"))]
const SHOWN_AT_OPENING: bool = true;

/// Shows the window opened hidden, in front, which enters full screen
/// (Windows); an error if it is already gone. Elsewhere, nothing: it is
/// already shown.
#[cfg(target_os = "windows")]
fn show_hidden(handle: WindowHandle<FullscreenViewer>, cx: &mut App) -> gpui::Result<()> {
    handle.update(cx, |_, window, _| window.activate_window())?;
    tracing::info!("full-screen window activated");
    Ok(())
}

#[cfg(not(target_os = "windows"))]
fn show_hidden(_: WindowHandle<FullscreenViewer>, _: &mut App) -> gpui::Result<()> {
    Ok(())
}

/// Passes the new state of its video to the open full-screen window;
/// already closed by the user: nothing.
pub(crate) fn follow(handle: WindowHandle<FullscreenViewer>, viewer: &ViewerView, cx: &mut App) {
    let updated = handle.update(cx, |full, window, cx| full.set(viewer, window, cx));
    if updated.is_err() {
        tracing::debug!("full-screen window already closed");
    }
}

/// Closes the full-screen window; already closed by the user: nothing.
pub(crate) fn close(handle: WindowHandle<FullscreenViewer>, cx: &mut App) {
    let closed = handle.update(cx, |viewer, window, cx| {
        viewer
            .surface
            .update(cx, |surface, _| surface.release(window));
        window.remove_window();
    });
    if closed.is_err() {
        tracing::debug!("full-screen window already closed");
    }
}

impl Render for FullscreenViewer {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme::current(cx);
        div()
            .id("fullscreen-viewer")
            .track_focus(&self.focus)
            .on_action(cx.listener(|viewer, _: &Cancel, _, _| {
                tracing::info!("full-screen window left by Escape");
                viewer.intents.send(exit(viewer.video));
            }))
            .relative()
            .size_full()
            // Opaque: nothing of the windows below shows around the image.
            .bg(t.color.video)
            .font_family(t.font.ui)
            .text_size(t.text.md)
            .child(self.surface.clone())
            .child(
                div().absolute().top(t.space.md).left(t.space.xl).child(
                    caption(ViewerLabel::EscapeFullscreen.text(self.lang), &t)
                        .text_color(t.color.on_video),
                ),
            )
    }
}
