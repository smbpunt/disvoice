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
//! [`ShareViewer`] also has the windows of each video opened and closed,
//! following the model, and what the system shows of them read
//! ([`super::open_windows`]). A single decoding chain per
//! video (that of the engine) and a single image of it displayed at a time:
//! each change first removes the image from where it no longer is, then shows
//! it where it goes.

use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use disvoice_client_core::app::{
    AppView, Intent, LauncherView, PlaybackIntent, TileStage, TileView, VideoId, VideoIntent,
    ViewerView,
};
use disvoice_client_core::i18n::Lang;
use gpui::{
    App, AppContext as _, Context, Entity, FocusHandle, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, Styled as _, Task, Window, div,
};
use tokio::sync::watch;

use super::VideoPlaces;
use super::bubble::{self, Bubble};
use super::open_windows::{self, OpenWindows};
use super::player_windows::PlayerSystems;
use super::video::{VideoSurface, Videos, show_video};
use super::video_places::{InPlace, in_place};
use super::video_tile::{self, Tile};
use crate::keys::{Cancel, FocusNext, FocusPrevious};
use crate::theme;

/// Time between two readings of the windows: with the time a change must last,
/// one is followed in less than half a second. GPUI does not say when a window
/// is hidden, and nothing tells it of a change in the stack on Windows.
pub(super) const READ_EVERY: Duration = Duration::from_millis(100);

/// Watched videos: the images in the call view, the windows of each.
pub(crate) struct ShareViewer {
    videos: Videos,
    viewers: Vec<ViewerView>,
    /// Tiles of the call view on screen, without those a window covers
    /// (F467).
    tiles: Vec<TileView>,
    /// Keyboard of each tile.
    focuses: HashMap<VideoId, FocusHandle>,
    /// Images in the call view, one per tile that shows its video, webcams
    /// over the shares included.
    surfaces: HashMap<VideoId, Entity<VideoSurface>>,
    /// Tile whose volume was last pressed.
    dragged: Rc<Cell<Option<VideoId>>>,
    places: VideoPlaces,
    windows: OpenWindows,
    /// Reading of the windows, as long as what they show matters: a video is
    /// watched, or one of mine is in the call view (F465, F467).
    reading: Option<Task<()>>,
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
        player: PlayerSystems,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let task = cx.spawn_in(window, async move |this, cx| {
            loop {
                let (viewers, tiles, preview, follows_windows) = {
                    let view = views.borrow_and_update();
                    let preview = view.launcher.as_ref().and_then(LauncherView::video);
                    let preview = preview.map(|video| (video, view.lang));
                    let viewers = view.share.viewers.clone();
                    (
                        viewers,
                        view.tiles_on_screen(),
                        preview,
                        view.follows_windows(),
                    )
                };
                let updated = this.update_in(cx, |this, window, cx| {
                    this.set(viewers, tiles, window, cx);
                    this.set_preview(preview, window, cx);
                    this.follow_system(follows_windows, window, cx);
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
            windows: OpenWindows::new(window, player),
            reading: None,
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
        for closed in self.windows.close_gone(&viewers, cx) {
            self.act(closed);
        }
        self.remove_gone(&tiles, window, cx);
        for viewer in viewers.iter().filter(|viewer| viewer.place.window_open()) {
            let refused = self.windows.follow_separate(viewer, &self.videos, cx);
            refused.into_iter().for_each(|action| self.act(action));
        }
        for tile in tiles.iter().flat_map(with_bubble) {
            self.follow_tile(tile, window, cx);
        }
        let main = open_windows::screen(window, cx);
        for viewer in viewers.iter().filter(|viewer| viewer.place.fullscreen()) {
            let windows = &mut self.windows;
            let refused = windows.follow_fullscreen(viewer, &self.videos, main, cx);
            refused.into_iter().for_each(|action| self.act(action));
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
        let tiles: Vec<_> = tiles.iter().flat_map(with_bubble).collect();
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
        let tile = self.controls(view, window, cx)?;
        let picture = self.surfaces.get(&video).cloned();
        let bubble = self.bubble(view, window, cx);
        Some(in_place(video, &self.places, move |room| {
            let picture = picture.map(|picture| {
                let picture = picture.into_any_element();
                bubble::over(picture, bubble, room)
            });
            video_tile::render(&tile, picture, room)
        }))
    }

    fn controls(&self, view: &TileView, window: &Window, cx: &App) -> Option<Tile> {
        let focus = self.focuses.get(&view.viewer.video)?.clone();
        // The bubble is within the tile of its share, but has its own frame.
        let bubble = view.viewer.bubble.as_deref();
        let bubble = bubble.and_then(|bubble| self.focuses.get(&bubble.tile.viewer.video));
        let in_bubble = bubble.is_some_and(|bubble| bubble.contains_focused(window, cx));
        Some(Tile {
            view: view.clone(),
            focused: focus.contains_focused(window, cx) && !in_bubble,
            focus,
            dragged: Rc::clone(&self.dragged),
            dragging: cx.has_active_drag(),
            moves: false,
            intents: self.videos.intents.clone(),
            theme: theme::current(cx),
        })
    }

    /// The webcam over the share of a tile (F482).
    fn bubble(&self, share: &TileView, window: &Window, cx: &App) -> Option<Bubble> {
        let view = share.viewer.bubble.as_deref()?;
        let picture = self.surfaces.get(&share.viewer.video)?;
        let surface = self.surfaces.get(&view.tile.viewer.video)?.clone();
        let tile = self.controls(&view.tile, window, cx)?;
        Some(Bubble {
            place: view.place,
            picture: picture.read(cx).picture_size(),
            tile: Tile {
                moves: true,
                ..tile
            },
            surface,
        })
    }

    /// Reads the windows as long as what they show matters, and tells the model
    /// what changed (F465).
    fn follow_system(&mut self, follows: bool, window: &Window, cx: &mut Context<Self>) {
        if !follows {
            self.reading = None;
            for change in self.windows.forget() {
                self.act(change);
            }
        } else if self.reading.is_none() {
            self.reading = Some(cx.spawn_in(window, async move |this, cx| {
                while this.update(cx, |this, _| this.read_system()).is_ok() {
                    cx.background_executor().timer(READ_EVERY).await;
                }
            }));
        }
    }

    fn read_system(&mut self) {
        for change in self.windows.changes() {
            self.act(change);
        }
        if let Some(report) = self.windows.pointer() {
            let moved = Intent::Playback(PlaybackIntent::Pointer(report));
            self.videos.intents.send(moved);
        }
    }

    fn act(&self, action: VideoIntent) {
        self.videos.intents.send(Intent::Video(action));
    }
}

/// A tile, and the one of the webcam over it when its picture is there: in
/// fullscreen, both are in the other window.
fn with_bubble(tile: &TileView) -> impl Iterator<Item = &TileView> {
    let bubble = tile.viewer.bubble.as_deref();
    let bubble = bubble.filter(|_| tile.stage == TileStage::Video);
    std::iter::once(tile).chain(bubble.map(|bubble| &bubble.tile))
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
