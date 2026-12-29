//! The windows of the YouTube player (F535): the separate one and the one that
//! fills a screen. Both show the same: the player, then the bar under it, never
//! one over another.

use disvoice_protocol::PlaybackMedia;

use super::super::model::AppModel;
use super::super::model::playback::video_of;
use super::super::model::share_viewer::ViewerPlace;
use super::super::playback::BarShown;
use super::super::states::ServerStates;
use super::super::viewer_window::WindowPlacement;
use super::{PlaybackBannerView, WatchView, banner, playback, watch};
use crate::i18n::ViewerLabel;

/// The video of my channel, watched outside the main window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayerWindowView {
    /// Which windows are open, and which one carries the player.
    pub place: ViewerPlace,
    /// Title of the video, and of the windows.
    pub title: String,
    /// Is the bar of the fullscreen drawn? It leaves by itself (F528); that of
    /// the separate window stays, even left behind.
    pub bar: BarShown,
    /// What plays, for the bar under the video, without the button of the
    /// queue: it opens in the main window.
    pub banner: PlaybackBannerView,
    /// Buttons, what to know, and what is read as long as the player is not
    /// there.
    pub watch: WatchView,
    /// Said in the separate window left behind fullscreen.
    pub behind: String,
    /// Where the separate window was last, to pass to
    /// [`crate::app::viewer_window_placement`].
    pub kept: Option<WindowPlacement>,
}

/// `None`: no window of the player is open. The music has nothing to show there
/// and changes nothing of it.
pub(super) fn view(model: &AppModel, states: &dyn ServerStates) -> Option<PlayerWindowView> {
    let place = model.playback.place();
    if place == ViewerPlace::Call {
        return None;
    }
    let channel = states.active_voice()?;
    let playing = video_of(channel, states)?;
    let status = playback::status(model, states)?;
    let lang = model.lang();
    Some(PlayerWindowView {
        place,
        title: playing.entry.title.to_string(),
        bar: model.playback.bar_shown(model.storage.clock.now()),
        banner: PlaybackBannerView {
            queue: None,
            ..banner::banner(model, states, (channel, PlaybackMedia::Video))?
        },
        watch: watch::watched(status, place, lang),
        behind: ViewerLabel::ShownFullscreen.text(lang).to_owned(),
        kept: model.player_window_kept().cloned(),
    })
}
