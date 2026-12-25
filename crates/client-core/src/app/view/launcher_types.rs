//! Launcher on screen (F448 to F455): its tabs, the preview, then the sources
//! to choose from or the settings, and its buttons. Every click carries the
//! intent it sends.

use std::sync::Arc;

use super::super::intent::{Intent, LauncherTab};
use super::select::SelectView;
use crate::media::{SourcePicture, VideoId};

/// Open launcher.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LauncherView {
    /// "Screens", "Applications", "Cameras".
    pub tabs: Vec<LauncherTabView>,
    /// Large preview, seen by the user alone.
    pub preview: LauncherPreviewView,
    /// Under the preview.
    pub body: LauncherBodyView,
    /// What went wrong last.
    pub problem: Option<String>,
    /// Opens the settings of the system, where the access to the camera is
    /// given (F449).
    pub camera_settings: Option<LauncherButtonView>,
    /// "Back", from the settings.
    pub back: Option<LauncherButtonView>,
    /// "Next", then "Share".
    pub forward: LauncherButtonView,
}

impl LauncherView {
    /// The video of the preview, if it has an image.
    pub fn video(&self) -> Option<VideoId> {
        match &self.preview {
            LauncherPreviewView::Video(video) => Some(*video),
            LauncherPreviewView::Text(_) => None,
        }
    }

    /// Sources offered now; empty when it does not list any.
    pub fn tiles(&self) -> &[SourceTileView] {
        match &self.body {
            LauncherBodyView::Sources { tiles, .. } => tiles,
            LauncherBodyView::Text(_)
            | LauncherBodyView::System(_)
            | LauncherBodyView::Settings(_) => &[],
        }
    }
}

/// Tab of the launcher.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LauncherTabView {
    /// Which one.
    pub tab: LauncherTab,
    /// Its name.
    pub label: String,
    /// The one shown.
    pub shown: bool,
    /// Why it is greyed (F448, F469).
    pub blocked: Option<String>,
}

/// Large preview.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LauncherPreviewView {
    /// The source chosen, live: this video of
    /// [`AppHandle::launcher_preview`](crate::app::AppHandle::launcher_preview).
    Video(VideoId),
    /// No image: nothing chosen, being opened, gone (F452).
    Text(String),
}

/// What is under the preview.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LauncherBodyView {
    /// Nothing to choose here, or not yet: why.
    Text(String),
    /// Thumbnails (Windows), or names of cameras (F453).
    Sources {
        /// Line over them, for the access to the camera (F449).
        notice: Option<String>,
        /// One per source; a click chooses it and never shares it (F450).
        tiles: Vec<SourceTileView>,
    },
    /// The system has its own picker (macOS): the button that opens it.
    System(LauncherButtonView),
    /// Settings of the source chosen (F454).
    Settings(LauncherSettingsView),
}

/// Source to choose.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceTileView {
    /// Its own on the screen, the same from one refresh to the next.
    pub id: String,
    /// Name of the screen, title of the window, name of the camera.
    pub name: String,
    /// Executable of the window.
    pub detail: Option<String>,
    /// What it looks like; none for a camera, nor before the first drawing.
    pub picture: Option<Arc<SourcePicture>>,
    /// A camera only has its name (F453): no room is kept for a picture.
    pub drawable: bool,
    /// The one of the preview, or being opened.
    pub chosen: bool,
    /// What a click sends.
    pub intent: Intent,
}

/// Settings before "Share".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LauncherSettingsView {
    /// What is about to be shared.
    pub name: String,
    /// Definition, and images per second except for a camera.
    pub selects: Vec<SelectView>,
    /// "Share the sound"; none for a camera.
    pub sound: Option<LauncherSoundView>,
}

/// "Share the sound" (F454).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LauncherSoundView {
    /// Its label.
    pub label: String,
    /// The sound goes with the picture.
    pub on: bool,
    /// Why it cannot: the system does not capture this sound (F122).
    pub missing: Option<String>,
    /// What a click sends.
    pub intent: Intent,
}

/// Button of the launcher.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LauncherButtonView {
    /// Its label.
    pub label: String,
    /// What a click sends; `None`: greyed.
    pub intent: Option<Intent>,
}
