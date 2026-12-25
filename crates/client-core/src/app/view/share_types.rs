//! Screen share on screen (F117–F125, F129): "Share" button,
//! permanent indicator of the outgoing share, shares in
//! progress of a voice channel and watched share.

use disvoice_protocol::VideoKind;

use super::super::intent::{Intent, VideoIntent};
use super::super::model::OwnShare;
use super::super::model::share_viewer::ViewerPlace;
use super::super::video_plan::DrawnSize;
use super::super::viewer_window::WindowPlacement;
use super::BubbleView;
use super::panel_types::SliderView;
use crate::i18n::{Lang, ViewerLabel, WebcamLabel};
use crate::media::VideoId;
use crate::servers::ServerId;

/// Screen share, outside the channel list.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ShareView {
    /// "Share" button, in voice only.
    pub button: Option<ShareButtonView>,
    /// Permanent indicator while sharing.
    pub sending: Option<SendingView>,
    /// Permanent indicator while my webcam is on.
    pub webcam: Option<String>,
    /// Why nothing of it goes out, although it is on.
    pub webcam_error: Option<String>,
    /// Watched videos, in the order they were added (F461).
    pub viewers: Vec<ViewerView>,
}

/// "Share" button (F448).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShareButtonView {
    /// "Share", or "Manage" once something is shared.
    pub label: String,
    /// Tooltip: the action, or why it is impossible.
    pub hint: String,
    /// What a click sends; `None`: nothing can be shared on this computer.
    pub intent: Option<Intent>,
    /// The menu open over it (F458).
    pub menu: Option<Vec<ShareMenuRow>>,
}

/// Row of the menu of the button (F458).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShareMenuRow {
    /// "Stop the webcam", "Add the webcam"...
    pub label: String,
    /// What a click sends.
    pub intent: Intent,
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
    /// My own, sent from here: is it shown in the call (F459)? What the
    /// button "Hide" or "Show" changes.
    pub own: Option<OwnShare>,
    /// How many watch it and who, for the sharer and the admins (F460).
    pub watchers: Option<String>,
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

/// Where the images of a video come from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ViewerFeed {
    /// Received from the server.
    Received,
    /// Taken here, before they leave (F459).
    Own,
}

/// Watched video, share or webcam (F120, F123, F461).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ViewerView {
    /// Server of the video.
    pub server: ServerId,
    /// Whose video, to name in the actions and to find its images.
    pub video: VideoId,
    /// Where these images come from.
    pub feed: ViewerFeed,
    /// "alice's screen"; the nickname alone for a webcam.
    pub title: String,
    /// Image requested, not yet accepted by the server.
    pub waiting: bool,
    /// State line under the title: "Requesting the image…", otherwise "No
    /// sound" (F122), otherwise nothing.
    pub status: Option<String>,
    /// How many watch this share and who, for the sharer and the admins
    /// (F460).
    pub watchers: Option<String>,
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
    /// Webcam of the same person over it (F482).
    pub bubble: Option<Box<BubbleView>>,
    /// Fullscreen button: "Fullscreen", or "Exit
    /// fullscreen" when it is open.
    pub fullscreen_button: String,
    /// Title of the separate window: "alice — screen share".
    pub window_title: String,
    /// Reminder of the main window as long as the separate window is
    /// open, whatever the main window shows: "alice's share
    /// open in a window", or their webcam.
    pub reminder: Option<String>,
    /// Kept place of the separate window (the last one closed of this kind),
    /// to pass to [`crate::app::viewer_window_placement`] with the connected
    /// screens. Does not change while it moves.
    pub window: Option<WindowPlacement>,
    /// Displayed language, for the texts that the share windows
    /// ask the catalogues for themselves (F187).
    pub lang: Lang,
}

impl ViewerView {
    /// Label of what stops watching it from its own window: a webcam, shown
    /// without being asked for, is hidden (F478).
    pub fn window_stop_label(&self) -> &'static str {
        match self.video.kind {
            VideoKind::Share => ViewerLabel::StopWatchingWindow.text(self.lang),
            VideoKind::Webcam => WebcamLabel::Hide.text(self.lang),
        }
    }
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
