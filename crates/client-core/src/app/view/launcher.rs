//! Launcher: projection of its state ([`crate::app::model::launcher`]).

use disvoice_protocol::{ShareAudio, ShareSource, VideoLimits, WebcamDefinition};

use super::super::intent::{Intent, LauncherIntent, LauncherTab, SelectId, WebcamIntent};
use super::super::model::launcher::{
    CameraTrouble, Launcher, Listing, Opened, Presence, Problem, Step,
};
use super::super::model::webcam::Preview;
use super::super::model::{AppModel, Previewed, TabBlock, definitions, paces};
use super::super::states::ServerStates;
use super::super::video_prefs::ShareSound;
use super::launcher_types::{
    LauncherBodyView, LauncherButtonView, LauncherPreviewView, LauncherSettingsView,
    LauncherSoundView, LauncherTabView, LauncherView, SourceTileView,
};
use super::select::SelectView;
use crate::i18n::{Lang, LauncherLabel, ShareText, WebcamLabel, WebcamText};
use crate::media::{
    CameraAccess, CameraError, CameraOption, ShareQuality, SourceOption, SourceTitle, VideoId,
};

/// The open launcher.
pub(super) fn view(model: &AppModel, states: &dyn ServerStates) -> Option<LauncherView> {
    let launcher = model.launcher.as_ref()?;
    let shown = Shown {
        model,
        states,
        launcher,
        lang: model.lang(),
    };
    Some(LauncherView {
        tabs: LauncherTab::ALL.map(|tab| shown.tab(tab)).to_vec(),
        preview: shown.preview(),
        body: shown.body(),
        problem: launcher
            .problem
            .as_ref()
            .map(|problem| shown.problem(problem)),
        camera_settings: shown.camera_settings(),
        back: (launcher.step == Step::Settings)
            .then(|| shown.button(LauncherLabel::Back, Some(LauncherIntent::Back))),
        forward: shown.forward(),
    })
}

struct Shown<'a> {
    model: &'a AppModel,
    states: &'a dyn ServerStates,
    launcher: &'a Launcher,
    lang: Lang,
}

impl Shown<'_> {
    fn text(&self, label: LauncherLabel) -> String {
        label.text(self.lang).to_owned()
    }

    fn button(&self, label: LauncherLabel, intent: Option<LauncherIntent>) -> LauncherButtonView {
        LauncherButtonView {
            label: self.text(label),
            intent: intent.map(Intent::Launcher),
        }
    }

    /// Why this tab is greyed.
    fn block(&self, tab: LauncherTab) -> Option<String> {
        let label = match self.model.tab_block(tab, self.states)? {
            TabBlock::NoShare(reason) => {
                return Some(ShareText::Unavailable(reason).text(self.lang));
            }
            TabBlock::NoCameras => LauncherLabel::NoCamerasHere,
            TabBlock::ShareNotAllowed => LauncherLabel::ShareNotAllowed,
            TabBlock::WebcamNotAllowed => LauncherLabel::WebcamNotAllowed,
            TabBlock::Starting => LauncherLabel::Starting,
        };
        Some(self.text(label))
    }

    fn tab(&self, tab: LauncherTab) -> LauncherTabView {
        LauncherTabView {
            tab,
            label: self.text(match tab {
                LauncherTab::Screens => LauncherLabel::Screens,
                LauncherTab::Windows => LauncherLabel::Windows,
                LauncherTab::Cameras => LauncherLabel::Cameras,
            }),
            shown: self.launcher.tab == tab,
            blocked: self.block(tab),
        }
    }

    fn preview(&self) -> LauncherPreviewView {
        let me = self.states.state(self.launcher.place.0);
        let me = me.map(|state| state.user_id());
        let previewed = self.model.launcher_needs(self.states).preview;
        if let (Some(previewed), Some(me)) = (previewed, me) {
            return LauncherPreviewView::Video(match previewed {
                Previewed::Source | Previewed::Share => VideoId::share(me),
                Previewed::Camera | Previewed::Webcam => VideoId::webcam(me),
            });
        }
        let opening = self.launcher.opening.as_ref().map(|opening| &opening.what);
        LauncherPreviewView::Text(self.text(match (&self.model.webcam.preview, opening) {
            (Preview::Opening(_), _) => LauncherLabel::OpeningCamera,
            (_, Some(Opened::System)) => match self.launcher.tab {
                LauncherTab::Windows => LauncherLabel::ChoosingWindow,
                LauncherTab::Screens | LauncherTab::Cameras => LauncherLabel::ChoosingScreen,
            },
            (_, Some(Opened::Listed(_) | Opened::Same)) => LauncherLabel::OpeningSource,
            (_, None) => match &self.launcher.chosen {
                Some(chosen) if chosen.presence == Presence::Gone => LauncherLabel::SourceGone,
                Some(_) | None => LauncherLabel::NothingChosen,
            },
        }))
    }

    fn body(&self) -> LauncherBodyView {
        if let Some(reason) = self.block(self.launcher.tab) {
            return LauncherBodyView::Text(reason);
        }
        match (self.launcher.step, self.launcher.tab.source()) {
            (Step::Settings, _) => LauncherBodyView::Settings(self.settings()),
            (Step::Source, Some(kind)) => self.sources(kind),
            (Step::Source, None) => self.cameras(),
        }
    }

    fn sources(&self, kind: ShareSource) -> LauncherBodyView {
        let (none, choose) = match kind {
            ShareSource::Screen | ShareSource::Unknown => {
                (LauncherLabel::NoScreen, LauncherLabel::ChooseScreen)
            }
            ShareSource::Window => (LauncherLabel::NoWindow, LauncherLabel::ChooseWindow),
        };
        let sources = match &self.launcher.listing {
            Listing::Loading => {
                return LauncherBodyView::Text(self.text(LauncherLabel::SearchingSources));
            }
            Listing::System => {
                let pick = Some(LauncherIntent::PickInSystem);
                return LauncherBodyView::System(self.button(choose, pick));
            }
            Listing::Listed(sources) => sources.iter().filter(|source| source.kind == kind),
        };
        let tiles: Vec<_> = sources.map(|source| self.source(source)).collect();
        if tiles.is_empty() {
            return LauncherBodyView::Text(self.text(none));
        }
        LauncherBodyView::Sources {
            notice: None,
            tiles,
        }
    }

    fn source(&self, source: &SourceOption) -> SourceTileView {
        let key = source.key;
        let chosen = match (&self.launcher.opening, &self.launcher.chosen) {
            (Some(opening), _) if opening.what != Opened::Same => {
                opening.what == Opened::Listed(key)
            }
            (_, Some(chosen)) => chosen.key == Some(key),
            (_, None) => false,
        };
        SourceTileView {
            id: format!("source-{}", key.0),
            name: self.title(&source.title),
            detail: source.process.clone(),
            picture: self.launcher.picture(key).cloned(),
            drawable: true,
            chosen,
            intent: Intent::Launcher(LauncherIntent::PickSource(key)),
        }
    }

    fn title(&self, title: &SourceTitle) -> String {
        match title {
            SourceTitle::Screen(screen) => ShareText::Screen(*screen).text(self.lang),
            SourceTitle::Window(title) => title.clone(),
        }
    }

    fn cameras(&self) -> LauncherBodyView {
        let cameras = &self.launcher.cameras;
        let Some(list) = &cameras.list else {
            return LauncherBodyView::Text(self.text(LauncherLabel::SearchingSources));
        };
        let notice = match cameras.access {
            CameraAccess::Denied => Some(LauncherLabel::AccessDenied),
            CameraAccess::NotAsked => Some(LauncherLabel::AccessNotAsked),
            CameraAccess::Granted => None,
        };
        if list.is_empty() {
            let none = notice.filter(|_| cameras.access == CameraAccess::Denied);
            return LauncherBodyView::Text(self.text(none.unwrap_or(LauncherLabel::NoCamera)));
        }
        LauncherBodyView::Sources {
            notice: notice.map(|label| self.text(label)),
            tiles: list.iter().map(|camera| self.camera(camera)).collect(),
        }
    }

    /// A camera shows its name alone, and only films once clicked (F453).
    fn camera(&self, camera: &CameraOption) -> SourceTileView {
        let chosen = self.model.webcam.preview.choice();
        SourceTileView {
            id: format!("camera-{}", camera.key.as_str()),
            name: camera.name.clone(),
            detail: None,
            picture: None,
            drawable: false,
            chosen: chosen.is_some_and(|chosen| chosen.camera == camera.key),
            intent: Intent::Webcam(WebcamIntent::Choose {
                camera: camera.key.clone(),
                definition: self.webcam_definition(),
            }),
        }
    }

    fn limits(&self) -> VideoLimits {
        let limits = self.model.launcher_limits(self.states);
        limits.unwrap_or_default()
    }

    /// The one kept, under the limit of the server (F454).
    fn webcam_definition(&self) -> WebcamDefinition {
        let kept = self.model.interface.video.webcam;
        kept.min(self.limits().webcam_definition)
    }

    fn settings(&self) -> LauncherSettingsView {
        match self.model.webcam.preview.choice() {
            Some(choice) => {
                let list = self.launcher.cameras.list.iter().flatten();
                let mut named = list.filter(|camera| camera.key == choice.camera);
                let name = named.next().map(|camera| camera.name.clone());
                LauncherSettingsView {
                    name: name.unwrap_or_else(|| self.text(LauncherLabel::Cameras)),
                    selects: vec![self.webcam_select(choice.definition)],
                    sound: None,
                }
            }
            None => self.share_settings(),
        }
    }

    fn share_settings(&self) -> LauncherSettingsView {
        let chosen = self.launcher.chosen.as_ref();
        let title = chosen.and_then(|chosen| chosen.title.as_ref());
        let name = match (title, chosen.map(|chosen| chosen.source)) {
            (Some(title), _) => self.title(title),
            (None, Some(ShareSource::Window)) => self.text(LauncherLabel::SystemWindow),
            (None, Some(ShareSource::Screen | ShareSource::Unknown) | None) => {
                self.text(LauncherLabel::SystemSource)
            }
        };
        let opening = self
            .launcher
            .opening
            .as_ref()
            .map(|opening| opening.quality);
        let quality = opening.or(chosen.map(|chosen| chosen.quality));
        let quality = quality.unwrap_or_default().within(&self.limits());
        let missing = chosen.is_some_and(|chosen| chosen.audio == ShareAudio::Silent);
        LauncherSettingsView {
            name,
            selects: self.share_selects(quality),
            sound: Some(LauncherSoundView {
                label: self.text(LauncherLabel::Sound),
                on: self.model.interface.video.sound == ShareSound::On && !missing,
                missing: missing.then(|| self.text(LauncherLabel::NoSound)),
                intent: Intent::Launcher(LauncherIntent::ToggleSound),
            }),
        }
    }

    fn share_selects(&self, quality: ShareQuality) -> Vec<SelectView> {
        let limits = self.limits();
        let definition = self.model.select(
            SelectId::new("launcher-definition"),
            self.text(LauncherLabel::DefinitionTitle),
            &quality.definition,
            definitions(&limits),
            |definition| self.text(LauncherLabel::Definition(*definition)),
            |definition| Intent::Launcher(LauncherIntent::SetDefinition(definition)),
        );
        let pace = self.model.select(
            SelectId::new("launcher-pace"),
            self.text(LauncherLabel::PaceTitle),
            &quality.smoothness,
            paces(&limits),
            |pace| self.text(LauncherLabel::Smoothness(*pace)),
            |pace| Intent::Launcher(LauncherIntent::SetSmoothness(pace)),
        );
        vec![definition, pace]
    }

    fn webcam_select(&self, current: WebcamDefinition) -> SelectView {
        let highest = self.limits().webcam_definition;
        let offered = WebcamDefinition::ALL.into_iter();
        self.model.select(
            SelectId::new("launcher-webcam-definition"),
            self.text(LauncherLabel::DefinitionTitle),
            &current.min(highest),
            offered.filter(|definition| *definition <= highest),
            |definition| self.text(LauncherLabel::WebcamDefinition(*definition)),
            |definition| Intent::Launcher(LauncherIntent::SetWebcamDefinition(definition)),
        )
    }

    fn problem(&self, problem: &Problem) -> String {
        match problem {
            Problem::Source(text) => text.text(self.lang).to_owned(),
            Problem::Camera(CameraTrouble::Refused(error)) => {
                let reason = WebcamLabel::from(*error).text(self.lang);
                WebcamText::OpenFailed(reason.to_owned()).text(self.lang)
            }
            Problem::Camera(CameraTrouble::Lost) => {
                WebcamLabel::PreviewGone.text(self.lang).to_owned()
            }
            Problem::Camera(CameraTrouble::Other(reason)) => {
                WebcamText::OpenFailed(reason.text(self.lang).to_owned()).text(self.lang)
            }
        }
    }

    /// Offered as soon as the system says no, before a click (macOS) or after
    /// one (Windows, which only says it then).
    fn camera_settings(&self) -> Option<LauncherButtonView> {
        let refused = Problem::Camera(CameraTrouble::Refused(CameraError::Denied));
        let denied = self.launcher.tab == LauncherTab::Cameras
            && self.block(LauncherTab::Cameras).is_none()
            && (self.launcher.cameras.access == CameraAccess::Denied
                || self.launcher.problem == Some(refused));
        let open = Some(LauncherIntent::OpenCameraSettings);
        denied.then(|| self.button(LauncherLabel::OpenSettings, open))
    }

    fn forward(&self) -> LauncherButtonView {
        let webcam = &self.model.webcam;
        let camera = self.launcher.tab == LauncherTab::Cameras;
        let source = self.launcher.ready().is_some();
        match self.launcher.step {
            Step::Source => {
                let ready = if camera {
                    webcam.preview.is_seen()
                } else {
                    source
                };
                let next = ready.then_some(LauncherIntent::Next);
                self.button(LauncherLabel::Next, next)
            }
            Step::Settings => {
                let ready = if camera {
                    webcam.can_share()
                } else {
                    self.model.can_share_source()
                };
                let share = ready.then_some(LauncherIntent::Share);
                self.button(LauncherLabel::Share, share)
            }
        }
    }
}
