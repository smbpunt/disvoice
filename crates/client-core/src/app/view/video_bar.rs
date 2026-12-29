//! The bar under the video (F528): what plays for everyone and what I may do of
//! it, with "Watch" and what follows for me alone. The same in the call, before
//! "Watch" as after, and in the windows of the player (F535).

use super::banner::{PlaybackBannerView, PlayingKind};
use super::{CallView, PlayerWindowView, WatchView};
use crate::app::playback::BarShown;
use crate::player::PlayerWindow;

/// What the bar draws.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VideoBar<'a> {
    /// Title, time, buttons that hold for everyone.
    pub banner: &'a PlaybackBannerView,
    /// "Watch", or the buttons and the sentence of who watches.
    pub watch: &'a WatchView,
}

/// The one line under the title: the bar keeps its height, whatever it says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BarLine<'a> {
    /// What to know now goes first: it says what to do, or why nothing is seen.
    Said(&'a str),
    /// Otherwise the state, nothing while it plays, and who asked for it.
    Usual {
        /// "En attente", "Chargement…", "En pause".
        state: Option<&'a str>,
        /// "Demandé par …".
        requester: &'a str,
    },
}

impl<'a> VideoBar<'a> {
    /// What the line says.
    pub fn line(self) -> BarLine<'a> {
        match &self.watch.note {
            Some(note) => BarLine::Said(note),
            None => BarLine::Usual {
                state: self.banner.state.as_deref(),
                requester: &self.banner.requester,
            },
        }
    }

    /// Everything, under the pointer: the bar cuts what is too long. The title,
    /// the longest, goes last: a window of the player has it as its own title.
    pub fn whole(self) -> String {
        let shown = [
            self.watch.note.as_deref(),
            self.banner.state.as_deref(),
            Some(self.banner.requester.as_str()),
            Some(self.banner.playing.title.as_str()),
        ];
        let shown: Vec<_> = shown.into_iter().flatten().collect();
        shown.join(" \u{b7} ")
    }

    /// Not watched yet: "Watch" is offered, greyed or not.
    pub fn offers(self) -> bool {
        self.watch.stop.is_none()
    }
}

impl CallView {
    /// The bar of the video, at the bottom of the call whether I watch or not;
    /// `None` without a video.
    pub fn video_bar(&self) -> Option<VideoBar<'_>> {
        let mut banners = self.banners.iter();
        Some(VideoBar {
            banner: banners.find(|one| one.playing.kind == PlayingKind::Video)?,
            watch: self.watch.as_ref()?,
        })
    }

    /// The banner of the music, at the top of the call; `None` while I watch
    /// there.
    pub fn music_banner(&self) -> Option<&PlaybackBannerView> {
        let mut banners = self.banners.iter();
        banners.find(|one| one.playing.kind == PlayingKind::Music)
    }

    /// Do I watch the video here: is its place kept?
    pub fn seats_the_player(&self) -> bool {
        self.watch.as_ref().is_some_and(|one| one.place.is_some())
    }
}

impl PlayerWindowView {
    /// The bar of this window; `None`: gone from the fullscreen, the video has
    /// its place.
    pub fn video_bar(&self, at: PlayerWindow) -> Option<VideoBar<'_>> {
        let gone = at == PlayerWindow::Fullscreen && self.bar == BarShown::Hidden;
        (!gone).then_some(VideoBar {
            banner: &self.banner,
            watch: &self.watch,
        })
    }

    /// Does this window look the same with `other`? The time that goes by is
    /// not drawn without a bar.
    pub fn looks_like(&self, other: &Self, at: PlayerWindow) -> bool {
        let drawn = |view: &Self| (view.place, view.behind.clone(), view.watch.clone());
        drawn(self) == drawn(other) && self.video_bar(at) == other.video_bar(at)
    }
}
