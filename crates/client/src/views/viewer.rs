//! Images of the watched videos in the call view (F185, F461), and windows of
//! each (F154).
//!
//! The images are not in the root tree: a notified entity
//! redraws every view that contains it, and the root (chat,
//! channels, call view) would be redrawn on every frame. [`ShareViewer`]
//! is therefore a sibling entity of the root, laid on top of it. The call
//! view only draws empty places, whose rectangle it records when they are put
//! on screen ([`VideoPlaces`]); [`ShareViewer`] paints in each its image
//! ([`VideoSurface`], in its own entity) and what goes over it
//! ([`super::video_tile`]), in the same draw turn. A new frame only redraws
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
use std::rc::Rc;
use std::sync::Arc;

use disvoice_client_core::app::{
    AppView, Intent, LauncherView, TileStage, TileView, VideoId, VideoIntent, ViewerPlace,
    ViewerView,
};
use disvoice_client_core::i18n::Lang;
use gpui::{
    App, AppContext as _, Context, Entity, FocusHandle, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, Styled as _, Task, Window, WindowHandle, div,
};
use tokio::sync::watch;

use super::VideoPlaces;
use super::share_window::{self, ShareWindow};
use super::video::{VideoSurface, Videos, show_video};
use super::video_places::{InPlace, in_place};
use super::video_tile::{self, Tile};
use super::viewer_window::{self, FullscreenViewer};
use crate::keys::{Cancel, FocusNext, FocusPrevious};
use crate::theme;

/// Watched videos: the images in the call view, the windows of each.
pub(crate) struct ShareViewer {
    videos: Videos,
    viewers: Vec<ViewerView>,
    /// Tiles of the call view on screen, without those a window covers
    /// (F467).
    tiles: Vec<TileView>,
    /// Keyboard of each tile.
    focuses: HashMap<VideoId, FocusHandle>,
    /// Images in the call view, one per tile that shows its video.
    surfaces: HashMap<VideoId, Entity<VideoSurface>>,
    /// Tile whose volume was last pressed.
    dragged: Rc<Cell<Option<VideoId>>>,
    places: VideoPlaces,
    windows: HashMap<VideoId, WindowHandle<ShareWindow>>,
    fullscreens: HashMap<VideoId, WindowHandle<FullscreenViewer>>,
    /// Image of the launcher, painted at its place there (F480).
    preview: Option<(VideoId, Entity<VideoSurface>)>,
    _views: Task<()>,
}

impl ShareViewer {
    /// Follows the engine screens to keep only the watched videos.
    pub(crate) fn new(
        mut views: watch::Receiver<Arc<AppView>>,
        videos: Videos,
        places: VideoPlaces,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let task = cx.spawn_in(window, async move |this, cx| {
            loop {
                let (viewers, tiles, preview) = {
                    let view = views.borrow_and_update();
                    let preview = view.launcher.as_ref().and_then(LauncherView::video);
                    let preview = preview.map(|video| (video, view.lang));
                    (view.share.viewers.clone(), view.tiles_on_screen(), preview)
                };
                let updated = this.update_in(cx, |this, window, cx| {
                    this.set(viewers, tiles, window, cx);
                    this.set_preview(preview, window, cx);
                });
                if updated.is_err() || views.changed().await.is_err() {
                    break;
                }
            }
        });
        Self {
            videos,
            viewers: Vec::new(),
            tiles: Vec::new(),
            focuses: HashMap::new(),
            surfaces: HashMap::new(),
            dragged: Rc::default(),
            places,
            windows: HashMap::new(),
            fullscreens: HashMap::new(),
            preview: None,
            _views: task,
        }
    }

    /// New state of the watched videos; nothing to do if it did not change.
    /// Removes each image from where it no longer is before showing it
    /// elsewhere.
    fn set(
        &mut self,
        viewers: Vec<ViewerView>,
        tiles: Vec<TileView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if viewers == self.viewers && tiles == self.tiles {
            return;
        }
        self.close_gone(&viewers, cx);
        self.remove_gone(&tiles, window, cx);
        for viewer in viewers.iter().filter(|viewer| viewer.place.window_open()) {
            self.follow_window(viewer, cx);
        }
        for tile in &tiles {
            self.follow_tile(tile, window, cx);
        }
        for viewer in viewers.iter().filter(|viewer| viewer.place.fullscreen()) {
            self.follow_fullscreen(viewer, cx);
        }
        self.viewers = viewers;
        self.tiles = tiles;
        cx.notify();
    }

    /// Shows the image of the launcher, or removes it.
    fn set_preview(
        &mut self,
        shown: Option<(VideoId, Lang)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let video = shown.map(|(video, _)| video);
        if self.preview.as_ref().map(|(video, _)| *video) == video {
            return;
        }
        if let Some((_, surface)) = self.preview.take() {
            surface.update(cx, |surface, _| surface.release(window));
        }
        self.preview = shown.map(|shown| {
            let surface = cx.new(|cx| VideoSurface::preview(shown, &self.videos, window, cx));
            (shown.0, surface)
        });
        cx.notify();
    }

    /// Removes the images, and the keyboard, of the tiles that no longer show
    /// them.
    fn remove_gone(&mut self, tiles: &[TileView], window: &mut Window, cx: &mut Context<Self>) {
        let tile = |video: &VideoId| tiles.iter().find(|tile| tile.viewer.video == *video);
        let shown = |video: &VideoId| tile(video).is_some_and(|t| t.stage == TileStage::Video);
        for (_, surface) in self.surfaces.extract_if(|video, _| !shown(video)) {
            show_video(&mut Some(surface), None, &self.videos, window, cx);
        }
        self.focuses.retain(|video, _| tile(video).is_some());
    }

    /// Shows or updates the image of a tile.
    fn follow_tile(&mut self, tile: &TileView, window: &mut Window, cx: &mut Context<Self>) {
        let video = tile.viewer.video;
        self.focuses
            .entry(video)
            .or_insert_with(|| cx.focus_handle().tab_stop(true).tab_index(0));
        if tile.stage == TileStage::Video {
            let mut surface = self.surfaces.remove(&video);
            show_video(&mut surface, Some(&tile.viewer), &self.videos, window, cx);
            self.surfaces
                .extend(surface.map(|surface| (video, surface)));
        }
    }

    /// The tile of a video, painted at its place.
    fn tile(&self, view: &TileView, window: &Window, cx: &App) -> Option<InPlace> {
        let video = view.viewer.video;
        let focus = self.focuses.get(&video)?.clone();
        let picture = self.surfaces.get(&video).cloned();
        let tile = Tile {
            view: view.clone(),
            focused: focus.contains_focused(window, cx),
            focus,
            dragged: Rc::clone(&self.dragged),
            dragging: cx.has_active_drag(),
            intents: self.videos.intents.clone(),
            theme: theme::current(cx),
        };
        Some(in_place(video, &self.places, move |room| {
            video_tile::render(&tile, picture.map(IntoElement::into_any_element), room)
        }))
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
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tiles = self.tiles.iter();
        let tiles: Vec<_> = tiles
            .filter_map(|tile| self.tile(tile, window, cx))
            .collect();
        let preview = self.preview.clone().map(|(video, surface)| {
            in_place(video, &self.places, move |_| surface.into_any_element())
        });
        // Layer on top of the root: only its tiles stop a click. When one has
        // the keyboard, its keys do not go through the root.
        div()
            .absolute()
            .inset_0()
            .on_action(cx.listener(|this, _: &Cancel, _, _| {
                this.videos.intents.send(Intent::Cancel);
            }))
            .on_action(|_: &FocusNext, window, _| window.focus_next())
            .on_action(|_: &FocusPrevious, window, _| window.focus_prev())
            .children(tiles)
            .children(preview)
    }
}
