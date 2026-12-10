//! Screen share on screen (F117–F125, F129): "Share" button,
//! permanent indicator of the outgoing share, source picker, shares in
//! progress of a voice channel and watched share.

use disvoice_protocol::UserId;

use super::super::model::share_viewer::ViewerPlace;
use super::super::viewer_window::WindowPlacement;
use super::panel_types::SliderView;
use crate::i18n::Lang;
use crate::servers::ServerId;

/// Screen share, outside the channel list.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ShareView {
    /// "Share" button, in voice only.
    pub button: Option<ShareButtonView>,
    /// Permanent indicator while sharing, with "Stop".
    pub sending: Option<SendingView>,
    /// Source picker open.
    pub picker: Option<PickerView>,
    /// Watched share.
    pub viewer: Option<ViewerView>,
}

/// Bouton « Partager » (F117, F129).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShareButtonView {
    /// Clickable: capable system, nothing in progress.
    pub enabled: bool,
    /// Tooltip: the action, or why it is impossible.
    pub hint: String,
}

/// Indicator of the outgoing share.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SendingView {
    /// "You are sharing a window", "Announcing the share…".
    pub label: String,
    /// L'image part.
    pub live: bool,
    /// Share without sound, told to the sharer (F122).
    pub silent: Option<String>,
    /// Current problem, in plain words (F125).
    pub error: Option<String>,
}

/// Source picker (F117, F121).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PickerView {
    /// What the picker shows.
    pub stage: PickerStageView,
    /// "Resolution: 1080p" or "Resolution: Source (1440p)".
    pub definition: String,
    /// "Frame rate: 30 frames/s" or "Frame rate: Smooth (60 frames/s)".
    pub smoothness: String,
    /// The two settings can still change.
    pub can_change_quality: bool,
}

/// Picker content.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PickerStageView {
    /// List being prepared.
    Loading,
    /// Sources to choose from (client picker).
    List(Vec<SourceItemView>),
    /// System picker to open (macOS), once the quality is chosen.
    System,
    /// Chosen source, or system picker open: the text says so.
    Waiting(String),
}

/// Source offered in the client picker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceItemView {
    /// Place in the list, to be returned by `ShareIntent::Pick`.
    pub index: usize,
    /// Window title or screen name.
    pub title: String,
    /// "Screen", "Window · notepad.exe", "… · minimized".
    pub detail: String,
}

/// Share in progress in a voice channel (F120).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShareItemView {
    /// Partageur.
    pub sharer: UserId,
    /// "alice shares their screen", "… a window".
    pub label: String,
    /// Sans son (F122).
    pub silent: bool,
    /// Currently watched.
    pub watching: bool,
    /// "Watch" offered: in this voice, share of another.
    pub can_watch: bool,
    /// "Stop" offered to an admin, for another's share (F124).
    pub can_stop: bool,
}

/// Watched share (F120, F123).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ViewerView {
    /// Server of the share.
    pub server: ServerId,
    /// Partageur.
    pub sharer: UserId,
    /// "alice's screen".
    pub title: String,
    /// Image requested, not yet accepted by the server.
    pub waiting: bool,
    /// State line under the title: "Requesting the image…", otherwise "No
    /// sound" (F122), otherwise nothing.
    pub status: Option<String>,
    /// Share volume, apart from the voices (F123).
    pub volume: SliderView,
    /// Where it is watched: call view, separate window or fullscreen
    /// (F154, F185).
    pub place: ViewerPlace,
    /// Fullscreen button: "Fullscreen", or "Exit
    /// fullscreen" when it is open.
    pub fullscreen_button: String,
    /// "Open in a window" offered: share in the call view,
    /// not fullscreen.
    pub window_button: bool,
    /// Title of the separate window: "alice — screen share".
    pub window_title: String,
    /// Reminder of the main window as long as the separate window is
    /// open, whatever the main window shows: "alice's share
    /// open in a window".
    pub reminder: Option<String>,
    /// Kept place of the separate window (that of its last closing),
    /// to pass to [`crate::app::viewer_window_placement`] with the connected
    /// screens. Does not change while it moves.
    pub window: Option<WindowPlacement>,
    /// Displayed language, for the texts that the share windows
    /// ask the catalogues for themselves (F187).
    pub lang: Lang,
}
