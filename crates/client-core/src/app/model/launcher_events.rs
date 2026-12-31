//! Launcher: answers of the engine (sources listed and drawn, captures open or
//! gone, cameras there are), why a tab is impossible (F448, F469), and what is
//! released without any action of the user (F486).

use std::sync::Arc;

use disvoice_protocol::{ShareAudio, ShareSource, VideoLimits};

use super::super::command::{Command, ShareCommand, WebcamCommand};
use super::super::intent::LauncherTab;
use super::super::states::ServerStates;
use super::AppModel;
use super::launcher::{
    CameraShelf, Capture, Chosen, Launcher, Listing, Opened, Presence, Problem, Step,
};
use super::launcher_actions::camera_effect;
use super::share::Outgoing;
use super::webcam::Preview;
use crate::i18n::{ShareLabel, ShareText, Translated};
use crate::media::{
    CameraAccess, CameraOption, Definition, PickError, ShareSupport, Smoothness, SourceKey,
    SourceOption, SourcePicture, UnavailableReason,
};
use crate::state::rights::ChannelAction;

/// Answer of the engine to the launcher.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum LauncherEvent {
    /// Screens and windows there are, or `None`: the system has its own
    /// picker.
    Listed(Option<Vec<SourceOption>>),
    /// What this source looks like now.
    Pictured(SourceKey, SourcePicture),
    /// The source chosen is captured, with its sound or not, or it failed.
    Opened(Result<(ShareSource, ShareAudio), PickError>),
    /// The source of the preview went away.
    SourceEnded,
    /// Cameras there are, and the access the system gives.
    Cameras(Vec<CameraOption>, CameraAccess),
}

/// Why a tab cannot be used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TabBlock {
    /// This system does not share screens (F129).
    NoShare(UnavailableReason),
    /// This system has no cameras.
    NoCameras,
    /// The right of the channel (F119, F469).
    ShareNotAllowed,
    /// Same, for the webcam (F469).
    WebcamNotAllowed,
    /// A share is being announced: nothing to change yet, nor to add.
    Starting,
}

/// What the engine keeps doing for the open launcher.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct LauncherNeeds {
    /// List and draw the sources of this kind, every 3 seconds (F452).
    pub(crate) sources: Option<ShareSource>,
    /// Read the cameras there are, then follow those that come and go.
    pub(crate) cameras: bool,
    /// Prepare these images for the preview.
    pub(crate) preview: Option<Previewed>,
}

/// Whose images the preview shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Previewed {
    /// Screen or window opened by the launcher.
    Source,
    /// The one that is shared, chosen in the launcher too.
    Share,
    /// Camera opened by the launcher.
    Camera,
    /// Camera that films for the channel, chosen in the launcher too.
    Webcam,
}

impl AppModel {
    /// Can anything be shared on this computer (F448)?
    pub(crate) fn can_share_here(&self) -> bool {
        self.share.support == ShareSupport::Available || self.webcam.here
    }

    /// Why this tab cannot be used now; `None`: it can.
    pub(crate) fn tab_block(
        &self,
        tab: LauncherTab,
        states: &dyn ServerStates,
    ) -> Option<TabBlock> {
        let place = self.voice_place(states);
        let state = place.and_then(|(server, channel)| Some((states.state(server)?, channel)));
        match tab {
            LauncherTab::Screens | LauncherTab::Windows => {
                if let ShareSupport::Unavailable(reason) = self.share.support {
                    return Some(TabBlock::NoShare(reason));
                }
                if !state.is_some_and(|(state, channel)| {
                    state.may_in(channel, ChannelAction::ShareScreen)
                }) {
                    return Some(TabBlock::ShareNotAllowed);
                }
                matches!(self.share.outgoing, Outgoing::Announcing(_)).then_some(TabBlock::Starting)
            }
            LauncherTab::Cameras => {
                if !self.webcam.here {
                    return Some(TabBlock::NoCameras);
                }
                let allowed = state.is_some_and(|(state, channel)| {
                    state.may_in(channel, ChannelAction::TurnWebcamOn)
                });
                (!allowed).then_some(TabBlock::WebcamNotAllowed)
            }
        }
    }

    /// Limits of the server where the launcher shares.
    pub(crate) fn launcher_limits(&self, states: &dyn ServerStates) -> Option<VideoLimits> {
        let (server, _) = self.launcher.as_ref()?.place;
        states.state(server).map(|state| state.video_limits())
    }

    /// What the engine must keep doing, read after each action or event:
    /// nothing goes on once the launcher is closed, however it was.
    pub(crate) fn launcher_needs(&self, states: &dyn ServerStates) -> LauncherNeeds {
        let Some(launcher) = &self.launcher else {
            return LauncherNeeds::default();
        };
        if self.tab_block(launcher.tab, states).is_some() {
            return LauncherNeeds::default();
        }
        let sources = launcher.tab.source();
        let choosing = launcher.step == Step::Source;
        LauncherNeeds {
            sources: sources.filter(|_| choosing),
            cameras: sources.is_none(),
            preview: match (&self.webcam.preview, &launcher.chosen) {
                (Preview::Open(_), _) => Some(Previewed::Camera),
                (Preview::Shared(_), _) => Some(Previewed::Webcam),
                (Preview::Off | Preview::Opening(_), Some(chosen)) => {
                    let previewed = match chosen.capture {
                        Capture::Shared => Previewed::Share,
                        Capture::Own | Capture::SharedAgain => Previewed::Source,
                    };
                    (chosen.presence == Presence::Here).then_some(previewed)
                }
                (Preview::Off | Preview::Opening(_), None) => None,
            },
        }
    }

    /// Answer of the engine.
    pub(super) fn launcher_event(&mut self, event: LauncherEvent) -> Vec<Command> {
        let Some(launcher) = &mut self.launcher else {
            // Closed in the meantime: a source that has just opened goes.
            return match event {
                LauncherEvent::Opened(Ok(_)) => vec![Command::Share(ShareCommand::Discard)],
                LauncherEvent::Opened(Err(_))
                | LauncherEvent::Listed(_)
                | LauncherEvent::Pictured(..)
                | LauncherEvent::SourceEnded
                | LauncherEvent::Cameras(..) => Vec::new(),
            };
        };
        match event {
            LauncherEvent::Listed(sources) => launcher.listed_again(sources),
            LauncherEvent::Pictured(key, picture) => launcher.drawn(key, picture),
            LauncherEvent::Opened(result) => {
                let commands = launcher.opened(result);
                self.keep_shared_settings();
                return commands;
            }
            LauncherEvent::SourceEnded => {
                if let Some(chosen) = &mut launcher.chosen {
                    chosen.presence = Presence::Gone;
                }
            }
            LauncherEvent::Cameras(list, access) => {
                let list = Some(list);
                launcher.cameras = CameraShelf { list, access };
            }
        }
        Vec::new()
    }

    /// The access to the cameras may have just been given, in the settings of
    /// the system or in answer to its question (F449).
    pub(super) fn read_cameras_again(&self) -> Vec<Command> {
        let shown = self.launcher.as_ref().map(|launcher| launcher.tab);
        let shown = shown.filter(|tab| *tab == LauncherTab::Cameras);
        let read = shown.map(|_| camera_effect(WebcamCommand::List));
        read.into_iter().collect()
    }

    /// After each action or event: a tab that became impossible (right
    /// withdrawn) captures nothing any more, and says why; settings of nothing
    /// are left; a menu with nothing to stop, or that a window has just covered,
    /// closes.
    pub(super) fn settle_launcher(&mut self, states: &dyn ServerStates) -> Vec<Command> {
        self.share.menu &= self.shares_something()
            && self.voice_place(states).is_some()
            && self.launcher.is_none()
            && self.nothing_over_the_chat();
        let Some(launcher) = &self.launcher else {
            return Vec::new();
        };
        if self.tab_block(launcher.tab, states).is_some() {
            return self.release_shown();
        }
        let followed = launcher.chosen.as_ref();
        let followed = followed.is_some_and(|chosen| chosen.capture != Capture::Own);
        if followed && self.share.outgoing.live().is_none() {
            // It was that of a share that is over.
            return self.release_shown();
        }
        let nothing = launcher.chosen.is_none() && self.webcam.preview == Preview::Off;
        if let Some(launcher) = self.launcher.as_mut().filter(|_| nothing) {
            launcher.step = Step::Source;
        }
        Vec::new()
    }
}

impl Launcher {
    /// List refreshed. The source of the preview stays, even out of the list:
    /// a window minimised meanwhile is only lost once its capture says so
    /// (F452).
    fn listed_again(&mut self, sources: Option<Vec<SourceOption>>) {
        let Some(sources) = sources else {
            self.listing = Listing::System;
            return;
        };
        self.pictures
            .retain(|key, _| sources.iter().any(|source| source.key == *key));
        self.listing = Listing::Listed(sources);
    }

    /// Picture refreshed: a source that can no longer be drawn keeps its
    /// previous one (F452).
    fn drawn(&mut self, key: SourceKey, picture: SourcePicture) {
        if self.listed(key).is_none() {
            return;
        }
        let picture = match (picture, self.pictures.remove(&key)) {
            (new @ SourcePicture::Thumbnail(_), _) | (new, None) => Arc::new(new),
            (new, Some(previous)) => {
                let kept = new.or_previous(SourcePicture::clone(&previous));
                // The same one, for the screen not to load it again.
                if kept == *previous {
                    previous
                } else {
                    Arc::new(kept)
                }
            }
        };
        self.pictures.insert(key, picture);
    }

    /// The source asked for is captured: it takes the preview. A failure
    /// leaves the previous one there, and says why unless the choice was
    /// given up (F448).
    fn opened(&mut self, result: Result<(ShareSource, ShareAudio), PickError>) -> Vec<Command> {
        let Some(opening) = self.opening.take() else {
            return match result {
                Ok(_) => vec![Command::Share(ShareCommand::Discard)],
                Err(_) => Vec::new(),
            };
        };
        let (source, audio) = match result {
            Ok(opened) => opened,
            Err(error) => {
                self.problem = source_trouble(&error).map(Problem::Source);
                return Vec::new();
            }
        };
        let (key, title, capture) = match opening.what {
            Opened::Listed(key) => {
                let title = self.listed(key).map(|source| source.title.clone());
                (Some(key), title, Capture::Own)
            }
            Opened::System => (None, None, Capture::Own),
            Opened::Same => {
                let same = self.chosen.take();
                same.map_or((None, None, Capture::Own), |chosen| {
                    let capture = match chosen.capture {
                        Capture::Own => Capture::Own,
                        Capture::Shared | Capture::SharedAgain => Capture::SharedAgain,
                    };
                    (chosen.key, chosen.title, capture)
                })
            }
        };
        self.chosen = Some(Chosen {
            key,
            title,
            source,
            audio,
            quality: opening.quality,
            presence: Presence::Here,
            capture,
        });
        Vec::new()
    }
}

/// Why a source does not open; nothing to say of a choice given up.
fn source_trouble(error: &PickError) -> Option<Translated> {
    match error {
        PickError::Cancelled => None,
        PickError::Unavailable(reason) => Some(Translated::new(|lang| {
            ShareText::Unavailable(*reason).text(lang)
        })),
        PickError::Gone => Some(ShareLabel::PickedSourceGone.translated()),
        PickError::Minimized => Some(ShareLabel::PickedWindowMinimized.translated()),
        PickError::Failed(why) => Some(Translated::new(|lang| {
            ShareText::PickFailed(why.clone()).text(lang)
        })),
    }
}

/// Definitions a share may take here.
pub(crate) fn definitions(limits: &VideoLimits) -> Vec<Definition> {
    let highest = Definition::highest(limits);
    let all = Definition::ALL.into_iter();
    all.filter(|definition| *definition <= highest).collect()
}

/// Paces a share may take here.
pub(crate) fn paces(limits: &VideoLimits) -> Vec<Smoothness> {
    match Smoothness::highest(limits) {
        Smoothness::Standard => vec![Smoothness::Standard],
        Smoothness::Fluid => Smoothness::ALL.to_vec(),
    }
}
