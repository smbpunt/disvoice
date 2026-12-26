//! Watched video in its separate window (F154): normal window,
//! resizable and movable, with the video, its volume if it is a share,
//! "Plein écran", "Ramener" and "Arrêter de regarder". The model
//! decides where the share is and where to open the window; here, we open it,
//! fill it, and give back to the model its close by the system and every
//! change of place.

use disvoice_client_core::app::{
    Intent, Screen, ScreenRect, VideoId, VideoIntent, ViewerPlace, ViewerView, WindowPlacement,
    viewer_window_placement,
};
use disvoice_client_core::i18n::ViewerLabel;
use gpui::{
    App, AppContext as _, Bounds, Context, Div, Entity, IntoElement, ParentElement as _,
    PlatformDisplay, Render, Styled as _, Subscription, Window, WindowBounds, WindowHandle,
    WindowOptions, div, point, px, size,
};

use super::bubble::WindowBubble;
use super::controls::chip;
use super::slider::slider;
use super::system_bar::SystemBar;
use super::video::{VideoSurface, Videos, show_video};
use super::widgets::{caption, watchers};
use crate::intents::Intents;
use crate::theme::{self, Theme};

/// Content of the share window.
pub(crate) struct ShareWindow {
    videos: Videos,
    viewer: ViewerView,
    /// Image, absent during full screen: a single surface at a time.
    surface: Option<Entity<VideoSurface>>,
    /// Webcam of the same person over it (F482).
    bubble: WindowBubble,
    /// Where it opened, until it moves: a place the user did not choose is not
    /// kept, or windows opened beside others would drift.
    opened_at: Option<WindowPlacement>,
    /// Its title bar follows the theme.
    _bar: Entity<SystemBar>,
    _bounds: Subscription,
}

impl ShareWindow {
    fn new(
        viewer: ViewerView,
        videos: Videos,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        // Close by the system: the model brings the share back into the call
        // view, then it is the one that has the window closed. A view
        // published in between therefore finds it still open, and does not
        // reopen it.
        let (closing, video) = (videos.intents.clone(), viewer.video);
        window.on_window_should_close(cx, move |_, _| {
            closing.send(Intent::Video(VideoIntent::BringBack(video)));
            false
        });
        let bounds = cx.observe_window_bounds(window, |this, window, cx| {
            let placement = placement_of(window, cx);
            if placement == this.opened_at {
                return;
            }
            if let Some(placement) = placement {
                this.opened_at = None;
                let video = this.viewer.video;
                let moved = Intent::PlaceViewerWindow(video, placement);
                this.videos.intents.send(moved);
            }
        });
        let mut this = Self {
            videos,
            viewer: viewer.clone(),
            surface: None,
            bubble: WindowBubble::new(cx),
            opened_at: placement_of(window, cx),
            _bar: SystemBar::new(window, cx),
            _bounds: bounds,
        };
        this.set(viewer, window, cx);
        this
    }

    /// New state of the watched video: image shown here only outside
    /// full screen; title following it.
    pub(crate) fn set(&mut self, viewer: ViewerView, window: &mut Window, cx: &mut Context<Self>) {
        let shown = (viewer.place == ViewerPlace::Window).then_some(&viewer);
        show_video(&mut self.surface, shown, &self.videos, window, cx);
        let webcam = shown.and_then(|viewer| viewer.bubble.as_deref());
        let webcam = webcam.map(|bubble| &bubble.tile.viewer);
        show_video(&mut self.bubble.surface, webcam, &self.videos, window, cx);
        if viewer.window_title != self.viewer.window_title {
            window.set_window_title(&viewer.window_title);
        }
        self.viewer = viewer;
        cx.notify();
    }
}

/// Opens the share window at the place given by the model, beside the `others`
/// already open (F464); `None` if
/// the system refuses it (the model then brings the share back into the
/// call view).
pub(crate) fn open(
    viewer: &ViewerView,
    videos: Videos,
    others: &[WindowPlacement],
    cx: &mut App,
) -> Option<WindowHandle<ShareWindow>> {
    let options = separate_options(&viewer.window_title, viewer.window.as_ref(), others, cx);
    let viewer = viewer.clone();
    let opened = cx.open_window(options, move |window, cx| {
        cx.new(|cx| ShareWindow::new(viewer, videos, window, cx))
    });
    match opened {
        Ok(handle) => Some(handle),
        Err(error) => {
            tracing::warn!("share window refused: {error}");
            None
        }
    }
}

/// A separate window at the place given by the model, beside the `others`.
pub(super) fn separate_options(
    title: &str,
    kept: Option<&WindowPlacement>,
    others: &[WindowPlacement],
    cx: &App,
) -> WindowOptions {
    let displays = cx.displays();
    let screens: Vec<Screen> = displays
        .iter()
        .filter_map(|display| screen_of(display.as_ref()))
        .collect();
    let primary = cx
        .primary_display()
        .and_then(|display| screen_of(display.as_ref()))
        .or_else(|| screens.first().cloned());
    let placement =
        primary.map(|primary| viewer_window_placement(kept, &primary, &screens, others));
    let display_id = placement.as_ref().and_then(|placement| {
        displays
            .iter()
            .find(|display| screen_of(display.as_ref()).is_some_and(|s| s.id == placement.screen))
            .map(|display| display.id())
    });
    WindowOptions {
        window_bounds: placement
            .map(|placement| WindowBounds::Windowed(bounds_of(placement.bounds))),
        display_id,
        titlebar: Some(gpui::TitlebarOptions {
            title: Some(title.to_owned().into()),
            ..gpui::TitlebarOptions::default()
        }),
        ..WindowOptions::default()
    }
}

/// Current place of an open share window.
pub(crate) fn placement(
    handle: WindowHandle<ShareWindow>,
    cx: &mut App,
) -> Option<WindowPlacement> {
    let placement = handle.update(cx, |_, window, cx| placement_of(window, cx));
    placement.ok().flatten()
}

/// Closes the share window.
pub(crate) fn close(handle: WindowHandle<ShareWindow>, cx: &mut App) {
    let closed = handle.update(cx, |share, window, cx| {
        show_video(&mut share.surface, None, &share.videos, window, cx);
        show_video(&mut share.bubble.surface, None, &share.videos, window, cx);
        window.remove_window();
    });
    if closed.is_err() {
        tracing::debug!("share window already closed");
    }
}

/// Screen as the model knows it; without a stable identifier, ignored.
fn screen_of(display: &dyn PlatformDisplay) -> Option<Screen> {
    let id = display.uuid().ok()?.to_string();
    Some(Screen {
        id,
        bounds: rect_of(display.bounds())?,
    })
}

/// Current place of the window: its screen, and its rectangle in the
/// size that `open_window` expects, so that the size round-trips
/// exactly (see [`opening_bounds`]).
pub(super) fn placement_of(window: &Window, cx: &App) -> Option<WindowPlacement> {
    let screen = screen_of(window.display(cx)?.as_ref())?;
    Some(WindowPlacement {
        screen: screen.id,
        bounds: rect_of(opening_bounds(window)?)?,
    })
}

/// macOS: `window_bounds()` returns the whole frame, title bar
/// included (`NSWindow::frame`), but `open_window` takes the size as
/// that of the content (`initWithContentRect`); the origin, for its part, is the top
/// left corner of the frame both ways (`setFrameTopLeftPoint`). We
/// therefore keep the origin of the frame and the size of the content. System full
/// screen: nothing kept.
#[cfg(target_os = "macos")]
fn opening_bounds(window: &Window) -> Option<Bounds<gpui::Pixels>> {
    match window.window_bounds() {
        WindowBounds::Windowed(frame) => Some(Bounds::new(frame.origin, window.viewport_size())),
        WindowBounds::Maximized(_) | WindowBounds::Fullscreen(_) => None,
    }
}

/// Windows (and elsewhere): `window_bounds()` already returns the rectangle of the
/// content, without maximization, the one `open_window` takes.
#[cfg(not(target_os = "macos"))]
fn opening_bounds(window: &Window) -> Option<Bounds<gpui::Pixels>> {
    Some(window.window_bounds().get_bounds())
}

/// Unit conversion: GPUI points to whole points.
fn rect_of(bounds: Bounds<gpui::Pixels>) -> Option<ScreenRect> {
    let whole = |value: gpui::Pixels| f32::from(value).round();
    ScreenRect::new(
        whole(bounds.origin.x) as i32,
        whole(bounds.origin.y) as i32,
        whole(bounds.size.width).max(0.) as u32,
        whole(bounds.size.height).max(0.) as u32,
    )
}

fn bounds_of(rect: ScreenRect) -> Bounds<gpui::Pixels> {
    Bounds::new(
        point(px(rect.x() as f32), px(rect.y() as f32)),
        size(px(rect.width() as f32), px(rect.height() as f32)),
    )
}

impl Render for ShareWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme::current(cx);
        let body = match &self.surface {
            Some(surface) => {
                let intents = &self.videos.intents;
                let bubble = self
                    .bubble
                    .render(&self.viewer, surface, intents, window, cx);
                let picture = div().relative().flex_1().min_h_0().child(surface.clone());
                picture.children(bubble)
            }
            None => div()
                .flex()
                .flex_1()
                .items_center()
                .justify_center()
                .child(caption(
                    ViewerLabel::ShownFullscreen.text(self.viewer.lang),
                    &t,
                )),
        };
        div()
            .flex()
            .flex_col()
            .size_full()
            .bg(t.color.background)
            .font_family(t.font.ui)
            .text_color(t.color.text)
            .text_size(t.text.md)
            .child(body)
            .child(controls(&self.viewer, &self.videos.intents, &t))
    }
}

/// State, who watches it (F460), volume and controls of the video, under the image.
fn controls(viewer: &ViewerView, intents: &Intents, t: &Theme) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .gap(t.space.md)
        .p(t.space.xl)
        .border_t(t.size.border)
        .border_color(t.color.divider)
        .bg(t.color.panel)
        .children(viewer.status.clone().map(|text| caption(text, t)))
        .children(
            viewer
                .watchers
                .clone()
                .map(|text| watchers("window-watchers", text, t)),
        )
        .children(
            viewer
                .sound
                .as_ref()
                .map(|sound| slider(&sound.volume, "window-share-volume", intents, t)),
        )
        .child(buttons(viewer, intents, t))
}

/// Its sound, "Fullscreen", "Bring back" and what stops watching it.
fn buttons(viewer: &ViewerView, intents: &Intents, t: &Theme) -> Div {
    let action =
        |action: fn(VideoId) -> VideoIntent| intents.on_click(Intent::Video(action(viewer.video)));
    let lang = viewer.lang;
    div()
        .flex()
        .gap(t.space.xs)
        .children(viewer.sound.as_ref().map(|sound| {
            let toggle = Some(action(VideoIntent::ToggleSound));
            chip("window-sound", sound.button.clone(), false, toggle, t)
        }))
        .child(chip(
            "window-fullscreen",
            viewer.fullscreen_button.clone(),
            false,
            Some(action(VideoIntent::ToggleFullscreen)),
            t,
        ))
        .child(chip(
            "window-bring-back",
            ViewerLabel::BringBack.text(lang),
            false,
            Some(action(VideoIntent::BringBack)),
            t,
        ))
        .child(chip(
            "window-stop",
            viewer.window_stop_label(),
            false,
            Some(action(VideoIntent::StopWatching)),
            t,
        ))
}
