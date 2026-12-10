//! Image of the watched share in the call view (F185), and share
//! windows (F154).
//!
//! The image is not in the root tree: a notified entity
//! redraws every view that contains it, and the root (chat,
//! channels, call view) would be redrawn on every frame. [`ShareViewer`]
//! is therefore a sibling entity of the root, laid on top of it. The call
//! view only draws an empty place ([`VideoSlot::marker`]), whose
//! rectangle it records when it is placed on screen; [`ShareViewer`]
//! paints the image ([`VideoSurface`], in its own entity) in that
//! rectangle, in the same draw turn. A new frame only redraws
//! the surface, this layer and the shell; the root and the backdrop, cached,
//! are reused as they are.
//!
//! [`ShareViewer`] also opens and closes, following the model, the separate
//! window ([`super::share_window`]) and the full-screen window
//! ([`super::viewer_window`]). A single decoding chain (that of the
//! engine) and a single image displayed at a time: each change
//! first removes the image from where it no longer is, then shows it where
//! it goes.

use std::cell::Cell;
use std::panic::Location;
use std::rc::Rc;
use std::sync::Arc;

use disvoice_client_core::app::{AppView, Intent, ShareIntent, VideoFeed, ViewerView};
use gpui::{
    AnyElement, App, Bounds, Context, Element, ElementId, Entity, GlobalElementId,
    InspectorElementId, IntoElement, LayoutId, ParentElement as _, Pixels, Render, Style,
    Styled as _, Task, Window, WindowHandle, canvas, div,
};
use tokio::sync::watch;

use super::share_window::{self, ShareWindow, show_video};
use super::video::VideoSurface;
use super::viewer_window::{self, FullscreenViewer};
use crate::intents::Intents;

/// Place of the image in the call view, in window coordinates:
/// recorded by the call view, read by [`ShareViewer`].
#[derive(Clone, Default)]
pub(crate) struct VideoSlot(Rc<Cell<Option<Bounds<Pixels>>>>);

impl VideoSlot {
    /// Forgets the place: the root is redrawn, perhaps without it.
    pub(crate) fn clear(&self) {
        self.0.set(None);
    }

    /// Empty place, of the full size of its parent, which records its
    /// rectangle when it is placed on screen.
    pub(crate) fn marker(&self) -> impl IntoElement {
        let slot = self.clone();
        canvas(
            move |bounds, _, _| slot.0.set(Some(bounds)),
            |_, _, _, _| {},
        )
        .size_full()
    }
}

/// Watched share: its image in the call view, its windows.
pub(crate) struct ShareViewer {
    intents: Intents,
    feed: VideoFeed,
    viewer: Option<ViewerView>,
    /// The image is on screen at the center of the call view (model).
    in_call: bool,
    /// Image in the call view; absent elsewhere.
    surface: Option<Entity<VideoSurface>>,
    slot: VideoSlot,
    window: Option<WindowHandle<ShareWindow>>,
    fullscreen: Option<WindowHandle<FullscreenViewer>>,
    _views: Task<()>,
}

impl ShareViewer {
    /// Follows the engine screens to keep only the watched share.
    pub(crate) fn new(
        mut views: watch::Receiver<Arc<AppView>>,
        feed: VideoFeed,
        intents: Intents,
        slot: VideoSlot,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let task = cx.spawn_in(window, async move |this, cx| {
            loop {
                let (viewer, in_call) = {
                    let view = views.borrow_and_update();
                    (view.share.viewer.clone(), view.share_in_call())
                };
                let updated =
                    this.update_in(cx, |this, window, cx| this.set(viewer, in_call, window, cx));
                if updated.is_err() || views.changed().await.is_err() {
                    break;
                }
            }
        });
        Self {
            intents,
            feed,
            viewer: None,
            in_call: false,
            surface: None,
            slot,
            window: None,
            fullscreen: None,
            _views: task,
        }
    }

    /// New state of the watched share; nothing to do if it did not change.
    /// Removes the image from where it no longer is before showing it elsewhere.
    fn set(
        &mut self,
        viewer: Option<ViewerView>,
        in_call: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if viewer == self.viewer && in_call == self.in_call {
            return;
        }
        let fullscreen = viewer.as_ref().filter(|viewer| viewer.place.fullscreen());
        if fullscreen.is_none()
            && let Some(handle) = self.fullscreen.take()
        {
            viewer_window::close(handle, cx);
        }
        if !in_call {
            show_video(&mut self.surface, None, &self.feed, window, cx);
        }
        self.follow_window(viewer.as_ref(), cx);
        if in_call {
            let lang = viewer.as_ref().map(|viewer| viewer.lang);
            show_video(&mut self.surface, lang, &self.feed, window, cx);
        }
        match (fullscreen, self.fullscreen) {
            (Some(viewer), Some(handle)) => {
                viewer_window::follow_lang(handle, &viewer.title, viewer.lang, cx);
            }
            (Some(viewer), None) => self.open_fullscreen(viewer, cx),
            (None, _) => {}
        }
        self.viewer = viewer;
        self.in_call = in_call;
        cx.notify();
    }

    /// Opens, updates or closes the separate window (F154).
    fn follow_window(&mut self, viewer: Option<&ViewerView>, cx: &mut Context<Self>) {
        let wanted = viewer.filter(|viewer| viewer.place.window_open());
        match (wanted, self.window.take()) {
            (Some(viewer), Some(handle)) => {
                let updated = handle.update(cx, |share, window, cx| {
                    share.set(viewer.clone(), window, cx);
                });
                // Window gone without going through the model: it brings the
                // share back into the call view, as for a close by
                // the system.
                match updated {
                    Ok(()) => self.window = Some(handle),
                    Err(_) => self.intents.send(Intent::Share(ShareIntent::BringBack)),
                }
            }
            (Some(viewer), None) => {
                self.window = share_window::open(viewer, self.feed.clone(), &self.intents, cx);
                // Window refused: the model brings the share back into the call
                // view.
                if self.window.is_none() {
                    self.intents.send(Intent::Share(ShareIntent::BringBack));
                }
            }
            (None, Some(handle)) => share_window::close(handle, cx),
            (None, None) => {}
        }
    }

    /// Opens the full-screen window, on the screen of the separate window if
    /// it is open, otherwise on the main screen.
    fn open_fullscreen(&mut self, viewer: &ViewerView, cx: &mut Context<Self>) {
        let display = self.window.and_then(|handle| {
            handle
                .update(cx, |_, window, cx| {
                    window.display(cx).map(|display| display.id())
                })
                .ok()
                .flatten()
        });
        let feed = self.feed.clone();
        self.fullscreen =
            viewer_window::open(&viewer.title, viewer.lang, feed, &self.intents, display, cx);
        // Window refused: the model goes back to where it came from.
        if self.fullscreen.is_none() {
            self.intents
                .send(Intent::Share(ShareIntent::ExitFullscreen));
        }
    }
}

impl Render for ShareViewer {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        // Action-less layer on top of the root: it stops no click.
        div()
            .absolute()
            .inset_0()
            .children(self.surface.clone().map(|surface| InSlot {
                slot: self.slot.clone(),
                surface,
                child: None,
            }))
    }
}

/// Surface of the image, placed at the rectangle recorded by the call view in the
/// same draw turn (the root is placed before this layer). Without a recorded
/// place (call view not yet up to date), nothing is painted.
struct InSlot {
    slot: VideoSlot,
    surface: Entity<VideoSurface>,
    child: Option<AnyElement>,
}

impl IntoElement for InSlot {
    type Element = Self;

    fn into_element(self) -> Self::Element {
        self
    }
}

impl Element for InSlot {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        (window.request_layout(Style::default(), [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.child = self.slot.0.get().map(|place| {
            let mut child = div()
                .w(place.size.width)
                .h(place.size.height)
                .child(self.surface.clone())
                .into_any_element();
            child.prepaint_as_root(place.origin, place.size.into(), window, cx);
            child
        });
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut Self::RequestLayoutState,
        _: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        if let Some(child) = &mut self.child {
            child.paint(window, cx);
        }
    }
}
