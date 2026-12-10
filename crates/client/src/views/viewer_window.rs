//! Watched share in full screen (F120), in its own window: the
//! main window keeps chat and channels, without redrawing them. Escape, or
//! the closing of the window by the system, hands control back to the call view
//! or to the share window.

use disvoice_client_core::app::{Intent, ShareIntent, VideoFeed};
use disvoice_client_core::i18n::{Lang, ViewerLabel};
use gpui::{
    App, AppContext as _, Bounds, Context, DisplayId, Entity, FocusHandle, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, Styled as _, Window, WindowBounds, WindowHandle,
    WindowOptions, div, px, size,
};

use super::video::VideoSurface;
use super::widgets::caption;
use crate::intents::Intents;
use crate::keys::Cancel;
use crate::theme;

/// Size of the window when the system gives no screen.
const FALLBACK_SIZE: (f32, f32) = (1280., 720.);

/// Content of the full-screen window.
pub(crate) struct FullscreenViewer {
    surface: Entity<VideoSurface>,
    intents: Intents,
    focus: FocusHandle,
    /// Displayed language, followed as soon as it changes (F186).
    lang: Lang,
}

impl FullscreenViewer {
    /// Displayed language: window texts, title and image wait.
    fn set_lang(&mut self, title: &str, lang: Lang, window: &mut Window, cx: &mut Context<Self>) {
        if lang != self.lang {
            self.lang = lang;
            window.set_window_title(title);
            self.surface
                .update(cx, |surface, cx| surface.set_lang(lang, cx));
            cx.notify();
        }
    }
}

impl FullscreenViewer {
    fn new(
        feed: VideoFeed,
        lang: Lang,
        intents: Intents,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let surface = cx.new(|cx| VideoSurface::new(feed, lang, window, cx));
        let focus = cx.focus_handle();
        window.focus(&focus);
        let closing = intents.clone();
        window.on_window_should_close(cx, move |_, _| {
            closing.send(exit());
            true
        });
        Self {
            surface,
            intents,
            focus,
            lang,
        }
    }
}

fn exit() -> Intent {
    Intent::Share(ShareIntent::ExitFullscreen)
}

/// Opens the full-screen window on the given screen (that of the
/// share window, F154), otherwise on the main screen; `None` if the system
/// refuses it (logged; the model then goes back to where it came from).
pub(crate) fn open(
    title: &str,
    lang: Lang,
    feed: VideoFeed,
    intents: &Intents,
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
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Fullscreen(bounds)),
        display_id: screen.map(|screen| screen.id()),
        titlebar: Some(gpui::TitlebarOptions {
            title: Some(title.to_owned().into()),
            ..gpui::TitlebarOptions::default()
        }),
        ..WindowOptions::default()
    };
    let intents = intents.clone();
    let opened = cx.open_window(options, move |window, cx| {
        cx.new(|cx| FullscreenViewer::new(feed, lang, intents, window, cx))
    });
    match opened {
        Ok(handle) => Some(handle),
        Err(error) => {
            tracing::warn!("full-screen window refused: {error}");
            None
        }
    }
}

/// Passes the displayed language to the open full-screen window;
/// already closed by the user: nothing.
pub(crate) fn follow_lang(
    handle: WindowHandle<FullscreenViewer>,
    title: &str,
    lang: Lang,
    cx: &mut App,
) {
    let updated = handle.update(cx, |viewer, window, cx| {
        viewer.set_lang(title, lang, window, cx);
    });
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
            .on_action(cx.listener(|viewer, _: &Cancel, _, _| viewer.intents.send(exit())))
            .relative()
            .size_full()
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
