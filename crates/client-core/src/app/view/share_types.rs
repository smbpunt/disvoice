//! Screen share on screen (F117–F125, F129): "Share" button,
//! permanent indicator of the outgoing share, source picker, shares in
//! progress of a voice channel and watched share.

use super::super::intent::VideoIntent;
use super::super::model::share_viewer::ViewerPlace;
use super::super::video_plan::DrawnSize;
use super::super::viewer_window::WindowPlacement;
use super::panel_types::SliderView;
use crate::i18n::Lang;
use crate::media::VideoId;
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
    /// Watched videos, in the order they were added (F461).
    pub viewers: Vec<ViewerView>,
}

/// "Share" button (F117, F129).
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
    /// The picture is being sent.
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
    /// "Screen", "Window · notepad.exe".
    pub detail: String,
}

/// Share in progress in a voice channel (F120).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShareItemView {
    /// The share, to name in the actions.
    pub video: VideoId,
    /// "alice shares their screen", "… a window".
    pub label: String,
    /// Without sound (F122).
    pub silent: bool,
    /// Currently watched.
    pub watching: bool,
    /// "Watch" offered: in this voice, share of another.
    pub can_watch: bool,
    /// "Stop" offered to an admin, for another's share (F124).
    pub can_stop: bool,
}

impl ShareItemView {
    /// What the button of the share does: "Watch", or "Stop watching" when it
    /// is `watching` (F461); `None`: no button.
    pub fn watch_button(&self) -> Option<VideoIntent> {
        if self.watching {
            Some(VideoIntent::StopWatching(self.video))
        } else {
            self.can_watch.then_some(VideoIntent::Watch(self.video))
        }
    }
}

/// Watched video, share or webcam (F120, F123, F461).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ViewerView {
    /// Server of the video.
    pub server: ServerId,
    /// Whose video, to name in the actions and to find its images.
    pub video: VideoId,
    /// "alice's screen"; the nickname alone for a webcam.
    pub title: String,
    /// Image requested, not yet accepted by the server.
    pub waiting: bool,
    /// State line under the title: "Requesting the image…", otherwise "No
    /// sound" (F122), otherwise nothing.
    pub status: Option<String>,
    /// Sound of the share; none for a webcam (F463).
    pub sound: Option<ViewerSoundView>,
    /// Shown large in the call view, the others small (F462).
    pub large: bool,
    /// My connection being too slow, the server sends less than what is
    /// displayed would need: "Connexion lente" (F487).
    pub slow: bool,
    /// Size at which the model believes it is drawn, to pass to
    /// [`DrawnSize::crossed`] with the real width (F468).
    pub drawn: Option<DrawnSize>,
    /// Where it is watched: call view, separate window or fullscreen
    /// (F154, F185).
    pub place: ViewerPlace,
    /// Fullscreen button: "Fullscreen", or "Exit
    /// fullscreen" when it is open.
    pub fullscreen_button: String,
    /// Title of the separate window: "alice — screen share".
    pub window_title: String,
    /// Reminder of the main window as long as the separate window is
    /// open, whatever the main window shows: "alice's share
    /// open in a window".
    pub reminder: Option<String>,
    /// Kept place of the separate window (the last one closed of this kind),
    /// to pass to [`crate::app::viewer_window_placement`] with the connected
    /// screens. Does not change while it moves.
    pub window: Option<WindowPlacement>,
    /// Displayed language, for the texts that the share windows
    /// ask the catalogues for themselves (F187).
    pub lang: Lang,
}

/// Sound of a watched share (F123, F463).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ViewerSoundView {
    /// Turned on, for me.
    pub on: bool,
    /// Button that turns it off, or on.
    pub button: String,
    /// Its volume, apart from the voices and from the other shares.
    pub volume: SliderView,
}
