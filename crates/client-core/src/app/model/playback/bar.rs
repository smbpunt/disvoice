//! The bar of the fullscreen (F528): what calls for it in the model, and when
//! it leaves. The rule is [`FullscreenBar`].

use std::time::{Duration, Instant};

use super::super::super::playback::{BarNeeded, BarShown, FullscreenBar};
use super::super::super::states::ServerStates;
use super::super::super::view;
use super::super::AppModel;
use super::PlaybackModel;
use crate::player::PointerReport;

impl PlaybackModel {
    /// Is the bar of the window of the player drawn? It only ever leaves in
    /// fullscreen.
    pub(crate) fn bar_shown(&self, now: Instant) -> BarShown {
        self.bar.map_or(BarShown::Shown, |bar| bar.shown(now))
    }

    /// Time left before it leaves.
    pub(super) fn bar_leaves_in(&self, now: Instant) -> Option<Duration> {
        self.bar.and_then(|bar| bar.leaves_in(now))
    }
}

impl AppModel {
    /// After each action or event: the fullscreen opened or closed, the
    /// progress is dragged or no longer, something is wrong or no longer.
    pub(super) fn follow_bar(&mut self, states: &dyn ServerStates) {
        if !self.playback.place().fullscreen() {
            self.playback.bar = None;
            return;
        }
        let now = self.storage.clock.now();
        let needed = if self.playback.drags_the_video() || view::player_in_trouble(self, states) {
            BarNeeded::Now
        } else {
            BarNeeded::No
        };
        let bar = &mut self.playback.bar;
        let bar = bar.get_or_insert_with(|| FullscreenBar::new(now));
        bar.needed(now, needed);
    }

    /// The mouse moved over the fullscreen.
    pub(super) fn pointer_over_the_player(&mut self, report: PointerReport) {
        let now = self.storage.clock.now();
        if let Some(bar) = &mut self.playback.bar {
            bar.pointer(now, report);
        }
    }

    /// A key was pressed there.
    pub(super) fn key_over_the_player(&mut self) {
        let now = self.storage.clock.now();
        if let Some(bar) = &mut self.playback.bar {
            bar.key(now);
        }
    }
}
