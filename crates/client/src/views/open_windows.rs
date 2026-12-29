//! The windows of the watched videos (F154, F464), opened and closed by
//! following the model: the separate one ([`super::share_window`]) and the
//! fullscreen one ([`super::viewer_window`]) of each. What the system shows of
//! them, and of the main window, goes back to the model (F465 to F467), which
//! alone decides what it changes. Those of the YouTube player are read with them
//! ([`super::player_windows`]).

use std::collections::HashMap;

use disvoice_client_core::app::{
    VideoId, VideoIntent, ViewerPlace, ViewerView, WindowOf, WindowReports,
};
use disvoice_client_core::player::{PointerReport, PointerReports};
use disvoice_platform::window::{SystemWindow, look};
use gpui::{App, DisplayId, Render, Window, WindowHandle};

use super::player_windows::PlayerSystems;
use super::share_window::{self, ShareWindow};
use super::video::Videos;
use super::viewer_window::{self, FullscreenViewer};

/// An open window, and the same one for the system.
struct Opened<T> {
    handle: WindowHandle<T>,
    /// `None` on a system that says nothing of it: always in sight.
    system: Option<SystemWindow>,
}

impl<T: Render> Opened<T> {
    fn new(handle: WindowHandle<T>, cx: &mut App) -> Self {
        let system = handle.update(cx, |_, window, _| SystemWindow::of(window));
        Self {
            handle,
            system: system.ok().flatten(),
        }
    }
}

/// Windows of the watched videos.
pub(super) struct OpenWindows {
    main: Option<SystemWindow>,
    separate: HashMap<VideoId, Opened<ShareWindow>>,
    fullscreen: HashMap<VideoId, Opened<FullscreenViewer>>,
    /// Those of the YouTube player, which the layer opens: one may cover
    /// another.
    player: PlayerSystems,
    reports: WindowReports,
    /// The mouse over the fullscreen of the player.
    pointer: PointerReports,
}

impl OpenWindows {
    /// None open yet, `main` being the main window.
    pub(super) fn new(main: &Window, player: PlayerSystems) -> Self {
        Self {
            main: SystemWindow::of(main),
            separate: HashMap::new(),
            fullscreen: HashMap::new(),
            player,
            reports: WindowReports::default(),
            pointer: PointerReports::default(),
        }
    }

    /// Closes the windows whose video left them, or is no longer watched; what
    /// to tell the model of it.
    pub(super) fn close_gone(&mut self, viewers: &[ViewerView], cx: &mut App) -> Vec<VideoIntent> {
        let mut closed = Vec::new();
        let placed = |video: &VideoId, open: fn(ViewerPlace) -> bool| {
            let mut viewers = viewers.iter();
            viewers.any(|viewer| viewer.video == *video && open(viewer.place))
        };
        let gone = |video: &VideoId, _: &mut _| !placed(video, ViewerPlace::fullscreen);
        for (video, opened) in self.fullscreen.extract_if(gone) {
            closed.extend(self.reports.closed(WindowOf::Fullscreen(video)));
            viewer_window::close(opened.handle, cx);
        }
        let gone = |video: &VideoId, _: &mut _| !placed(video, ViewerPlace::window_open);
        for (video, opened) in self.separate.extract_if(gone) {
            closed.extend(self.reports.closed(WindowOf::Separate(video)));
            share_window::close(opened.handle, cx);
        }
        closed
    }

    /// Opens or updates the separate window of a video (F154), beside those
    /// already open. What to tell the model if it cannot be: the video goes
    /// back into the call view, as for a close by the system.
    pub(super) fn follow_separate(
        &mut self,
        viewer: &ViewerView,
        videos: &Videos,
        cx: &mut App,
    ) -> Option<VideoIntent> {
        let open = match self.separate.remove(&viewer.video) {
            Some(opened) => {
                let updated = opened.handle.update(cx, |share, window, cx| {
                    share.set(viewer.clone(), window, cx);
                });
                updated.is_ok().then_some(opened)
            }
            None => {
                let others = self.separate.values();
                let others: Vec<_> = others
                    .filter_map(|opened| share_window::placement(opened.handle, cx))
                    .collect();
                share_window::open(viewer, videos.clone(), &others, cx)
                    .map(|handle| Opened::new(handle, cx))
            }
        };
        let Some(opened) = open else {
            return Some(VideoIntent::BringBack(viewer.video));
        };
        self.separate.insert(viewer.video, opened);
        None
    }

    /// Opens or updates the fullscreen window of a video (F464): it opens on
    /// the screen where the video is, that of its separate window, or `main`,
    /// that of the main window. What to tell the model if it cannot be: the
    /// video goes back to where it came from.
    pub(super) fn follow_fullscreen(
        &mut self,
        viewer: &ViewerView,
        videos: &Videos,
        main: Option<DisplayId>,
        cx: &mut App,
    ) -> Option<VideoIntent> {
        if let Some(opened) = self.fullscreen.get(&viewer.video) {
            viewer_window::follow(opened.handle, viewer, cx);
            return None;
        }
        let display = match self.separate.get(&viewer.video) {
            Some(opened) => {
                let display = opened.handle.update(cx, |_, window, cx| screen(window, cx));
                display.ok().flatten()
            }
            None => main,
        };
        let Some(handle) = viewer_window::open(viewer, videos, display, cx) else {
            return Some(VideoIntent::ExitFullscreen(viewer.video));
        };
        let opened = Opened::new(handle, cx);
        self.fullscreen.insert(viewer.video, opened);
        None
    }

    /// What the system now shows of all the windows: what to tell the model,
    /// nothing if nothing changed.
    pub(super) fn changes(&mut self) -> Vec<VideoIntent> {
        let closed = self.player.take_closed().into_iter();
        let mut changes: Vec<_> = closed
            .filter_map(|window| self.reports.closed(window))
            .collect();
        let player = self.player.open();
        let main = self.main.iter().map(|main| (WindowOf::Main, main));
        let separate = self.separate.iter().filter_map(|(video, opened)| {
            let system = opened.system.as_ref()?;
            Some((WindowOf::Separate(*video), system))
        });
        let fullscreen = self.fullscreen.iter().filter_map(|(video, opened)| {
            let system = opened.system.as_ref()?;
            Some((WindowOf::Fullscreen(*video), system))
        });
        let (windows, systems): (Vec<_>, Vec<_>) = main
            .chain(separate)
            .chain(fullscreen)
            .chain(player.iter().map(|(window, system)| (*window, system)))
            .unzip();
        // Nothing can be said while the screen is locked or asleep: as before.
        let Some(looks) = look(&systems) else {
            return changes;
        };
        let open = windows.into_iter().zip(looks).collect();
        changes.extend(self.reports.changes(open));
        changes
    }

    /// The mouse over the fullscreen of the YouTube player, only read while it
    /// is open (F528): what to tell the model, nothing if it did not move.
    pub(super) fn pointer(&mut self) -> Option<PointerReport> {
        let open = self.player.open();
        let mut windows = open.iter();
        let fullscreen = windows.find(|(window, _)| *window == WindowOf::PlayerFullscreen);
        let Some((_, system)) = fullscreen else {
            self.pointer = PointerReports::default();
            return None;
        };
        self.pointer
            .read(system.pointer()?, self.player.in_fullscreen())
    }

    /// Nothing is watched any more: no window is followed, the main one
    /// included.
    pub(super) fn forget(&mut self) -> Vec<VideoIntent> {
        self.reports.changes(Vec::new())
    }
}

/// Screen a window is on.
pub(super) fn screen(window: &Window, cx: &App) -> Option<DisplayId> {
    window.display(cx).map(|display| display.id())
}
