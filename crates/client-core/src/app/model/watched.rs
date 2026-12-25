//! The videos one watches (F461 to F463), pure state: which, in which order,
//! and for each its place, its sound, its volume and the size at which it is
//! drawn. What is received of each follows from it by
//! [`crate::app::video_plan`], and from nothing else.

use disvoice_protocol::{VideoKind, ViewAudio};

use super::share_viewer::ViewerPlace;
use crate::app::video_plan::DrawnSize;
use crate::app::viewer_window::WindowPlacement;
use crate::audio::UserVolume;
use crate::media::VideoId;

/// Where the request for a video stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum WatchState {
    /// Asked for (`set_video_views`), not yet accepted: already awaited, its
    /// image shows as soon as it arrives.
    Requested,
    /// Accepted once, and asked for again on a new session.
    Resuming,
    /// Accepted.
    Viewing,
}

/// A watched video.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Watched {
    pub(crate) video: VideoId,
    pub(crate) state: WatchState,
    /// Call view, window or fullscreen (F154, F185).
    pub(crate) place: ViewerPlace,
    /// Its sound, as chosen; always off for a webcam (F463).
    pub(crate) sound: ViewAudio,
    pub(crate) volume: UserVolume,
    /// Size last reported by the interface.
    pub(crate) drawn: Option<DrawnSize>,
    /// The one its version follows: `drawn`, once the resize is over (F468).
    pub(crate) settled: Option<DrawnSize>,
    /// Last place of its separate window, until it closes.
    pub(crate) moved: Option<WindowPlacement>,
}

/// Watched videos, in the order they were added.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct WatchList {
    videos: Vec<Watched>,
    /// The one shown large in the call view (F462).
    large: Option<VideoId>,
    /// Places of the windows closed with their video.
    left: Vec<(VideoKind, WindowPlacement)>,
}

impl WatchList {
    pub(crate) fn iter(&self) -> impl Iterator<Item = &Watched> {
        self.videos.iter()
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.videos.is_empty()
    }

    pub(crate) fn get(&self, video: VideoId) -> Option<&Watched> {
        self.videos.iter().find(|watched| watched.video == video)
    }

    pub(crate) fn get_mut(&mut self, video: VideoId) -> Option<&mut Watched> {
        let mut videos = self.videos.iter_mut();
        videos.find(|watched| watched.video == video)
    }

    pub(crate) fn large(&self) -> Option<VideoId> {
        self.large
    }

    /// Adds a video to the call view; nothing if it is already watched. A
    /// share is heard at once if no other is watched (F463), and starts at
    /// `volume`.
    pub(crate) fn add(&mut self, video: VideoId, volume: UserVolume) {
        if self.get(video).is_some() {
            return;
        }
        let mut shares = self.videos.iter();
        let other = shares.any(|watched| watched.video.kind == VideoKind::Share);
        let sound = match video.kind {
            VideoKind::Share if !other => ViewAudio::On,
            VideoKind::Share | VideoKind::Webcam => ViewAudio::Off,
        };
        self.videos.push(Watched {
            video,
            state: WatchState::Requested,
            place: ViewerPlace::Call,
            sound,
            volume,
            drawn: None,
            settled: None,
            moved: None,
        });
    }

    /// Keeps these videos only; the sound of the others stays as it is: none
    /// turns on by itself (F463).
    pub(crate) fn retain(&mut self, keep: impl Fn(&Watched) -> bool) {
        for gone in self.videos.extract_if(.., |watched| !keep(watched)) {
            let kind = gone.video.kind;
            self.left.extend(gone.moved.map(|moved| (kind, moved)));
            self.large.take_if(|large| *large == gone.video);
        }
        self.forget_large_alone();
    }

    /// Every video is to be asked for again, on a new session.
    pub(crate) fn ask_again(&mut self) {
        for watched in &mut self.videos {
            watched.state = match watched.state {
                WatchState::Requested => WatchState::Requested,
                WatchState::Resuming | WatchState::Viewing => WatchState::Resuming,
            };
        }
    }

    /// Sound of a share, turned on or off; the others do not change (F463).
    pub(crate) fn toggle_sound(&mut self, video: VideoId) {
        let share = |watched: &&mut Watched| watched.video.kind == VideoKind::Share;
        if let Some(watched) = self.get_mut(video).filter(share) {
            watched.sound = match watched.sound {
                ViewAudio::On => ViewAudio::Off,
                ViewAudio::Off => ViewAudio::On,
            };
        }
    }

    /// Share over which this webcam is drawn, in a bubble (F482): that of the
    /// same person, wherever it is watched, unless the webcam is shown large or
    /// apart.
    pub(crate) fn carrier(&self, webcam: VideoId) -> Option<&Watched> {
        let own_place = self.get(webcam)?.place;
        let small = own_place == ViewerPlace::Call && self.large != Some(webcam);
        let small = small && webcam.kind == VideoKind::Webcam;
        self.get(VideoId::share(webcam.user)).filter(|_| small)
    }

    /// Large, or back to the grid (F462): only for a video of the call view.
    pub(crate) fn toggle_large(&mut self, video: VideoId) {
        let here = self.get(video);
        if here.is_some_and(|watched| watched.place == ViewerPlace::Call) {
            self.large = (self.large != Some(video)).then_some(video);
            self.forget_large_alone();
        }
    }

    /// Moves a video; its size there is not known yet. One that leaves the
    /// call view for its window is no longer the large one.
    pub(crate) fn move_to(&mut self, video: VideoId, place: ViewerPlace) {
        let Some(watched) = self.get_mut(video) else {
            return;
        };
        if watched.place == place {
            return;
        }
        watched.place = place;
        watched.drawn = None;
        watched.settled = None;
        if place.window_open() {
            self.large.take_if(|large| *large == video);
            self.forget_large_alone();
        }
    }

    /// A share is large among several: once no other is left in the call view,
    /// the next one added is the same size as those there (F462). A webcam is
    /// large by itself: otherwise it goes back to its owner's place (F479).
    fn forget_large_alone(&mut self) {
        let mut videos = self.videos.iter();
        let others = videos.any(|watched| {
            let share = watched.video.kind == VideoKind::Share;
            share && !watched.place.window_open() && self.large != Some(watched.video)
        });
        self.large
            .take_if(|large| large.kind == VideoKind::Share && !others);
    }

    /// The versions follow the sizes reported so far.
    pub(crate) fn settle_sizes(&mut self) {
        for watched in &mut self.videos {
            watched.settled = watched.drawn;
        }
    }

    /// Last places of the separate windows that have just closed, once.
    pub(crate) fn closed_windows(&mut self) -> Vec<(VideoKind, WindowPlacement)> {
        let mut places = std::mem::take(&mut self.left);
        let closed = self.videos.iter_mut();
        let closed = closed.filter(|watched| !watched.place.window_open());
        places.extend(closed.filter_map(|watched| {
            let moved = watched.moved.take()?;
            Some((watched.video.kind, moved))
        }));
        places
    }
}

#[cfg(test)]
mod tests;
