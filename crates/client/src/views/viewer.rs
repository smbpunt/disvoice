//! Image of the watched video in the call view (F185), and windows of each
//! (F154).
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
//! ([`super::viewer_window`]) of each video. A single decoding chain per
//! video (that of the engine) and a single image of it displayed at a time:
//! each change first removes the image from where it no longer is, then shows
//! it where it goes.

use std::cell::Cell;
use std::collections::HashMap;
use std::panic::Location;
use std::rc::Rc;
use std::sync::Arc;

use disvoice_client_core::app::{AppView, Intent, VideoId, VideoIntent, ViewerPlace, ViewerView};
use gpui::{
    AnyElement, App, Bounds, Context, Element, ElementId, Entity, GlobalElementId,
    InspectorElementId, IntoElement, LayoutId, ParentElement as _, Pixels, Render, Style,
    Styled as _, Task, Window, WindowHandle, canvas, div,
};
use tokio::sync::watch;

use super::share_window::{self, ShareWindow};
use super::video::{VideoSurface, Videos, show_video};
use super::viewer_window::{self, FullscreenViewer};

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

/// Watched videos: the image in the call view, the windows of each.
pub(crate) struct ShareViewer {
    videos: Videos,
    viewers: Vec<ViewerView>,
    /// The video whose image is on screen at the center of the call view
    /// (model).
    in_call: Option<VideoId>,
    /// Image in the call view; absent elsewhere.
    surface: Option<Entity<VideoSurface>>,
    slot: VideoSlot,
    windows: HashMap<VideoId, WindowHandle<ShareWindow>>,
    fullscreens: HashMap<VideoId, WindowHandle<FullscreenViewer>>,
    _views: Task<()>,
}

impl ShareViewer {
    /// Follows the engine screens to keep only the watched videos.
    pub(crate) fn new(
        mut views: watch::Receiver<Arc<AppView>>,
        videos: Videos,
        slot: VideoSlot,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let task = cx.spawn_in(window, async move |this, cx| {
            loop {
                let (viewers, in_call) = {
                    let view = views.borrow_and_update();
                    (view.share.viewers.clone(), view.video_in_call())
                };
                let updated = this.update_in(cx, |this, window, cx| {
                    this.set(viewers, in_call, window, cx)
                });
                if updated.is_err() || views.changed().await.is_err() {
                    break;
                }
            }
        });
        Self {
            videos,
            viewers: Vec::new(),
            in_call: None,
            surface: None,
            slot,
            windows: HashMap::new(),
            fullscreens: HashMap::new(),
            _views: task,
        }
    }

    /// New state of the watched videos; nothing to do if it did not change.
    /// Removes each image from where it no longer is before showing it
    /// elsewhere.
    fn set(
        &mut self,
        viewers: Vec<ViewerView>,
        in_call: Option<VideoId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if viewers == self.viewers && in_call == self.in_call {
            return;
        }
        let shown = viewers.iter().find(|viewer| Some(viewer.video) == in_call);
        self.close_gone(&viewers, cx);
        if in_call != self.in_call {
            show_video(&mut self.surface, None, &self.videos, window, cx);
        }
        for viewer in viewers.iter().filter(|viewer| viewer.place.window_open()) {
            self.follow_window(viewer, cx);
        }
        show_video(&mut self.surface, shown, &self.videos, window, cx);
        for viewer in viewers.iter().filter(|viewer| viewer.place.fullscreen()) {
            self.follow_fullscreen(viewer, cx);
        }
        self.viewers = viewers;
        self.in_call = in_call;
        cx.notify();
    }

    /// Closes the windows whose video left them, or is no longer watched.
    fn close_gone(&mut self, viewers: &[ViewerView], cx: &mut Context<Self>) {
        let placed = |video: &VideoId, open: fn(ViewerPlace) -> bool| {
            let mut viewers = viewers.iter();
            viewers.any(|viewer| viewer.video == *video && open(viewer.place))
        };
        let gone = |video: &VideoId, _: &mut _| !placed(video, ViewerPlace::fullscreen);
        for (_, handle) in self.fullscreens.extract_if(gone) {
            viewer_window::close(handle, cx);
        }
        let gone = |video: &VideoId, _: &mut _| !placed(video, ViewerPlace::window_open);
        for (_, handle) in self.windows.extract_if(gone) {
            share_window::close(handle, cx);
        }
    }

    /// Opens or updates the separate window of a video (F154).
    fn follow_window(&mut self, viewer: &ViewerView, cx: &mut Context<Self>) {
        let open = match self.windows.remove(&viewer.video) {
            Some(handle) => {
                let updated = handle.update(cx, |share, window, cx| {
                    share.set(viewer.clone(), window, cx);
                });
                updated.is_ok().then_some(handle)
            }
            None => share_window::open(viewer, self.videos.clone(), cx),
        };
        match open {
            Some(handle) => {
                self.windows.insert(viewer.video, handle);
            }
            // Window refused, or gone without going through the model: it
            // brings the video back into the call view, as for a close by the
            // system.
            None => self.act(VideoIntent::BringBack(viewer.video)),
        }
    }

    /// Opens or updates the full-screen window of a video: it opens on the
    /// screen of its separate window if there is one, otherwise on the main
    /// screen.
    fn follow_fullscreen(&mut self, viewer: &ViewerView, cx: &mut Context<Self>) {
        if let Some(handle) = self.fullscreens.get(&viewer.video) {
            viewer_window::follow(*handle, viewer, cx);
            return;
        }
        let display = self.windows.get(&viewer.video).and_then(|handle| {
            handle
                .update(cx, |_, window, cx| {
                    window.display(cx).map(|display| display.id())
                })
                .ok()
                .flatten()
        });
        match viewer_window::open(viewer, &self.videos, display, cx) {
            Some(handle) => {
                self.fullscreens.insert(viewer.video, handle);
            }
            // Window refused: the model goes back to where it came from.
            None => self.act(VideoIntent::ExitFullscreen(viewer.video)),
        }
    }

    fn act(&self, action: VideoIntent) {
        self.videos.intents.send(Intent::Video(action));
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
