//! The user's actions on the launcher (F448 to F455, F458): opening it,
//! changing tab, choosing a screen or a window, its settings, "Share". A
//! camera is chosen in `webcam`.

use disvoice_protocol::{ClientMessage, ShareAudio, WebcamDefinition};

use super::super::command::{Command, ShareCommand, ShareRequest, WebcamCommand};
use super::super::intent::{Intent, LauncherIntent, LauncherTab};
use super::super::states::ServerStates;
use super::super::video_prefs::ShareSound;
use super::AppModel;
use super::launcher::{Capture, Chosen, Launcher, Listing, Opened, Opening, Presence, Step};
use super::message_menu::keeps_menu;
use super::share::{Outgoing, OwnShare, SentSound, SharedSource, request};
use super::webcam::{Filming, Preview};
use crate::i18n::ShareLabel;
use crate::media::{PickRequest, ShareQuality, SourceKey};

impl Launcher {
    fn open(&mut self, what: Opened, request: PickRequest, quality: ShareQuality) -> Vec<Command> {
        self.problem = None;
        self.opening = Some(Opening { what, quality });
        vec![Command::Share(ShareCommand::Open { request, quality })]
    }
}

impl AppModel {
    pub(super) fn launcher_intent(
        &mut self,
        action: LauncherIntent,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        match action {
            LauncherIntent::Open(tab) => self.open_launcher(tab, states),
            LauncherIntent::Change => self.change_shared(states),
            LauncherIntent::ToggleMenu => {
                self.share.menu = !self.share.menu && self.shares_something();
                Vec::new()
            }
            LauncherIntent::CloseMenu => {
                self.share.menu = false;
                Vec::new()
            }
            LauncherIntent::ShowTab(tab) => self.show_tab(tab, states),
            LauncherIntent::PickSource(key) => self.pick_listed(key, states),
            LauncherIntent::PickInSystem => self.pick_in_system(states),
            LauncherIntent::Next => self.next_step(),
            LauncherIntent::Back => self.previous_step(),
            LauncherIntent::SetDefinition(definition) => self.set_quality(
                |quality| ShareQuality {
                    definition,
                    ..quality
                },
                states,
            ),
            LauncherIntent::SetSmoothness(smoothness) => self.set_quality(
                |quality| ShareQuality {
                    smoothness,
                    ..quality
                },
                states,
            ),
            LauncherIntent::ToggleSound => self.toggle_share_sound(states),
            LauncherIntent::SetWebcamDefinition(definition) => {
                self.set_webcam_definition(definition, states)
            }
            LauncherIntent::OpenCameraSettings => {
                vec![camera_effect(WebcamCommand::OpenSettings)]
            }
            LauncherIntent::Share => self.share_launcher(states),
            LauncherIntent::Close => self.close_launcher(),
        }
    }

    /// Before any action: the open menu of the button closes, except for the
    /// click that toggles it and what is not a gesture of the user. Escape
    /// that closes it does nothing else. `true` if the action is used up.
    pub(super) fn share_menu_takes(&mut self, intent: &Intent) -> bool {
        let own = *intent == Intent::Launcher(LauncherIntent::ToggleMenu);
        if own || keeps_menu(intent) || !std::mem::take(&mut self.share.menu) {
            return false;
        }
        *intent == Intent::Cancel
    }

    /// Is something of mine shared, or about to be: the button then opens its
    /// menu (F458)?
    pub(crate) fn shares_something(&self) -> bool {
        self.share.outgoing != Outgoing::Idle || self.webcam.filming != Filming::Off
    }

    /// Opens the launcher, where something can be shared: nothing is captured
    /// yet (F453, F455).
    pub(super) fn open_launcher(
        &mut self,
        tab: LauncherTab,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        self.share.menu = false;
        if self.launcher.is_some() {
            return Vec::new();
        }
        let Some(place) = self.voice_place(states) else {
            self.notice = Some(ShareLabel::JoinVoiceToShare.translated());
            return Vec::new();
        };
        if !self.can_share_here() {
            return Vec::new();
        }
        let free = |tab: &LauncherTab| self.tab_block(*tab, states).is_none();
        let first = LauncherTab::ALL.into_iter().find(free);
        let shown = Some(tab).filter(free).or(first).unwrap_or(tab);
        self.share.place = Some(place);
        self.launcher = Some(Launcher::new(place, shown));
        self.tab_shown(shown);
        Vec::new()
    }

    /// The tab already open goes back to its list: nothing hides behind it.
    fn show_tab(&mut self, tab: LauncherTab, states: &dyn ServerStates) -> Vec<Command> {
        let open = self.launcher.as_ref().map(|open| open.tab);
        if open == Some(tab) {
            return self.previous_step();
        }
        if open.is_none() || self.tab_block(tab, states).is_some() {
            return Vec::new();
        }
        // One rule for every kind of source: what is no longer looked at is
        // no longer captured (F486).
        let commands = self.release_shown();
        if let Some(launcher) = &mut self.launcher {
            launcher.tab = tab;
            launcher.problem = None;
        }
        self.tab_shown(tab);
        commands
    }

    /// What is already shared is shown as soon as its tab opens, as it is: the
    /// camera that films for the channel (F453), the screen or the window
    /// (F458).
    fn tab_shown(&mut self, tab: LauncherTab) {
        if tab == LauncherTab::Cameras
            && let Filming::Live { choice, .. } = &self.webcam.filming
        {
            self.webcam.preview = Preview::Shared(choice.clone());
        }
        if let (Some(launcher), Some(shared)) = (&mut self.launcher, self.share.outgoing.live())
            && tab.source() == Some(shared.source)
        {
            launcher.chosen = Some(Chosen::shared(shared));
        }
        self.keep_shared_settings();
    }

    /// Releases the source of the preview, open or not yet, and goes back to
    /// the choice. A webcam that is on goes on.
    pub(super) fn release_shown(&mut self) -> Vec<Command> {
        let Some(launcher) = &mut self.launcher else {
            return Vec::new();
        };
        launcher.step = Step::Source;
        let opening = launcher.opening.take().is_some();
        let chosen = launcher.chosen.take();
        // The capture of the share itself goes on.
        let chosen = chosen.is_some_and(|chosen| chosen.capture != Capture::Shared);
        let mut commands = self.end_camera_preview();
        if opening || chosen {
            commands.push(Command::Share(ShareCommand::Discard));
        }
        commands
    }

    /// Closes the launcher, with every capture it started (F455).
    pub(super) fn close_launcher(&mut self) -> Vec<Command> {
        let commands = self.release_shown();
        self.launcher = None;
        commands
    }

    /// Open launcher at the step of the choice, on a tab that is possible.
    fn choosing(&mut self, states: &dyn ServerStates) -> Option<&mut Launcher> {
        let tab = self.launcher.as_ref()?.tab;
        if self.tab_block(tab, states).is_some() {
            return None;
        }
        let launcher = self.launcher.as_mut()?;
        (launcher.step == Step::Source).then_some(launcher)
    }

    /// Click on a thumbnail. The previous source stays in the preview until
    /// this one opens.
    fn pick_listed(&mut self, key: SourceKey, states: &dyn ServerStates) -> Vec<Command> {
        let quality = self.share_quality(states);
        let Some(launcher) = self.choosing(states) else {
            return Vec::new();
        };
        let kind = launcher.listed(key).map(|source| source.kind);
        if kind.is_none() || kind != launcher.tab.source() {
            return Vec::new();
        }
        let already = match &launcher.opening {
            Some(opening) => opening.what == Opened::Listed(key),
            None => launcher
                .ready()
                .is_some_and(|chosen| chosen.key == Some(key)),
        };
        if already {
            return Vec::new();
        }
        launcher.open(Opened::Listed(key), PickRequest::Listed(key), quality)
    }

    /// "Choose": the picker of the system, on the kind of this tab. Clicked
    /// again, it comes back in front.
    fn pick_in_system(&mut self, states: &dyn ServerStates) -> Vec<Command> {
        let quality = self.share_quality(states);
        let Some(launcher) = self.choosing(states) else {
            return Vec::new();
        };
        let Some(kind) = launcher.tab.source() else {
            return Vec::new();
        };
        if launcher.listing != Listing::System {
            return Vec::new();
        }
        launcher.open(Opened::System, PickRequest::System(Some(kind)), quality)
    }

    /// To the settings, once something is seen in the preview.
    fn next_step(&mut self) -> Vec<Command> {
        let camera = self.webcam.preview.is_seen();
        if let Some(launcher) = &mut self.launcher
            && (camera || launcher.ready().is_some())
        {
            launcher.step = Step::Settings;
            launcher.problem = None;
        }
        Vec::new()
    }

    fn previous_step(&mut self) -> Vec<Command> {
        if let Some(launcher) = &mut self.launcher {
            launcher.step = Step::Source;
        }
        Vec::new()
    }

    fn toggle_share_sound(&mut self, states: &dyn ServerStates) -> Vec<Command> {
        let sound = &mut self.interface.video.sound;
        *sound = sound.toggled();
        let mut commands = vec![Command::SaveInterface(self.interface.clone())];
        // The share in progress keeps its sound until "Share": it is captured
        // a second time, as with another quality.
        let shown = self.launcher.as_ref();
        let shown = shown.filter(|launcher| launcher.opening.is_none());
        let as_it_is = shown.and_then(|launcher| launcher.chosen.as_ref());
        if as_it_is.is_some_and(|chosen| chosen.capture == Capture::Shared) {
            commands.extend(self.capture_again(|quality| quality, states));
        }
        commands
    }

    /// Quality chosen for the shares, brought down to what this server allows
    /// without forgetting it (F454).
    fn share_quality(&self, states: &dyn ServerStates) -> ShareQuality {
        let quality = self.interface.video.quality();
        let limits = self.launcher_limits(states);
        limits.map_or(quality, |limits| quality.within(&limits))
    }

    /// Another definition or pace: the same source is captured again, seen
    /// before it goes out.
    fn set_quality(
        &mut self,
        change: impl Fn(ShareQuality) -> ShareQuality,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let Some(again) = self.capture_again(&change, states) else {
            return Vec::new();
        };
        let kept = change(self.interface.video.quality());
        self.interface.video.set_quality(kept);
        vec![Command::SaveInterface(self.interface.clone()), again]
    }

    /// Captures the source of the preview a second time, its quality changed by
    /// `change`: the picker of the system is not asked again (F456). `None`:
    /// nothing to capture, or a value above the limits, which is not offered.
    fn capture_again(
        &mut self,
        change: impl Fn(ShareQuality) -> ShareQuality,
        states: &dyn ServerStates,
    ) -> Option<Command> {
        let limits = self.launcher_limits(states)?;
        let launcher = self.launcher.as_mut()?;
        let chosen = launcher.chosen.as_ref()?;
        let current = match &launcher.opening {
            Some(opening) => opening.quality,
            None => chosen.quality,
        };
        let wanted = change(current.within(&limits));
        if chosen.presence == Presence::Gone || wanted.within(&limits) != wanted {
            return None;
        }
        launcher.problem = None;
        launcher.opening = Some(Opening {
            what: Opened::Same,
            quality: wanted,
        });
        Some(Command::Share(ShareCommand::Recapture(wanted)))
    }

    fn set_webcam_definition(
        &mut self,
        definition: WebcamDefinition,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let limits = self.launcher_limits(states);
        if limits.is_none_or(|limits| definition > limits.webcam_definition) {
            return Vec::new();
        }
        self.interface.video.webcam = definition;
        let mut commands = vec![Command::SaveInterface(self.interface.clone())];
        if let Some(choice) = self.webcam.preview.choice() {
            let mut choice = choice.clone();
            choice.definition = definition;
            commands.extend(self.choose_camera(choice, states));
        }
        commands
    }

    /// "Share", the only way out of this computer: what is in the preview is
    /// announced to the server, and the launcher closes.
    fn share_launcher(&mut self, states: &dyn ServerStates) -> Vec<Command> {
        let Some(launcher) = &self.launcher else {
            return Vec::new();
        };
        if launcher.step != Step::Settings || self.tab_block(launcher.tab, states).is_some() {
            return Vec::new();
        }
        if launcher.tab == LauncherTab::Cameras {
            if !self.webcam.can_share() {
                return Vec::new();
            }
            let commands = self.share_camera();
            self.launcher = None;
            return commands;
        }
        let server = launcher.place.0;
        let Some(chosen) = launcher.ready().filter(|_| self.can_share_source()) else {
            return Vec::new();
        };
        let (shared, capture) = (self.to_share(chosen), chosen.capture);
        self.launcher = None;
        if self.share.outgoing.live().is_some() {
            return self.share_change(server, shared, capture);
        }
        let (source, audio) = (shared.source, shared.sound.audio());
        self.share.outgoing = Outgoing::Announcing(shared);
        self.share.own = OwnShare::Shown;
        let start = ClientMessage::StartShare { source, audio };
        vec![
            Command::Share(ShareCommand::Announce(audio)),
            request(server, start, ShareRequest::Start),
        ]
    }

    /// The source chosen, with the settings of the launcher.
    fn to_share(&self, chosen: &Chosen) -> SharedSource {
        SharedSource {
            key: chosen.key,
            title: chosen.title.clone(),
            source: chosen.source,
            sound: match (chosen.audio, self.interface.video.sound) {
                (ShareAudio::Silent, _) => SentSound::NotCaptured,
                (ShareAudio::WithAudio, ShareSound::Off) => SentSound::LeftOut,
                (ShareAudio::WithAudio, ShareSound::On) => SentSound::Sent,
            },
            quality: chosen.quality,
            wanted: self.interface.video.quality(),
        }
    }
}

pub(super) fn camera_effect(command: WebcamCommand) -> Command {
    Command::Share(ShareCommand::Webcam(command))
}
