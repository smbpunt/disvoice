//! Navigation on screen (F164 to F166, F182, F228): what the top row
//! carries, and the call bar, shown on every screen while in voice, except
//! on the settings page.

use super::super::intent::{Intent, ProfileIntent, Slider};
use super::super::model::AppModel;
use super::super::panels::Panel;
use super::super::states::ServerStates;
use super::panels::slider;
use super::{
    MainView, NicknameNoteView, SearchBarView, SliderView, VideoReminderView, search, watch,
};
use crate::i18n::VoiceLabel;

/// Top bar tab (F164).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavTab {
    /// « Accueil ».
    Home,
    /// « Vos serveurs ».
    Servers,
}

/// Call bar (F166, F182). Microphone, headset, share and link state
/// are those of [`super::AppView`] (`controls`, `share`, `voice`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallBarView {
    /// Voices volume, from 0 to 100% (F182).
    pub volume: SliderView,
    /// Outside the call view: "room / server"; a click sends
    /// `Intent::OpenCall`, which brings back the call view (F166).
    pub place: Option<String>,
    /// Outside the call view, a share is watched without being shown
    /// elsewhere: "You are watching {nickname}'s share" (F185). It
    /// continues, without image.
    pub watching: Option<String>,
    /// Outside the call view, a video is watched in it: paused, and how to see
    /// it (F535).
    pub video: Option<VideoReminderView>,
}

/// What the top row, title bar of the window, carries (F228).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TitleBarView {
    /// Outside a server: logo, tabs with this one open, settings and my
    /// avatar (F164).
    Navigation(NavTab),
    /// In an open server: the search bar (F220).
    Search(SearchBarView),
    /// Server offline or connecting: only room to move the window (F165,
    /// F228).
    Blank,
}

impl TitleBarView {
    /// Open tab, outside a server.
    pub fn tab(&self) -> Option<NavTab> {
        match self {
            Self::Navigation(tab) => Some(*tab),
            Self::Search(_) | Self::Blank => None,
        }
    }
}

/// Top row for the screen: tabs only outside a server (F164, F165), the
/// search bar only in an open server (F220).
pub(super) fn title_bar(model: &AppModel, main: &MainView) -> TitleBarView {
    match main {
        MainView::Empty | MainView::Home(_) => TitleBarView::Navigation(NavTab::Home),
        MainView::Servers(_) => TitleBarView::Navigation(NavTab::Servers),
        MainView::Server(server) => TitleBarView::Search(search::bar(model, &server.name)),
        MainView::Offline(_) => TitleBarView::Blank,
    }
}

/// Call bar: as long as one is in voice, except on the settings page
/// (F166). Outside the call view (F181), voice room chat included
/// (F184), it names the room and the server, and the watched share
/// (F185).
pub(super) fn call_bar(model: &AppModel, states: &dyn ServerStates) -> Option<CallBarView> {
    match model.panel {
        Some(Panel::Settings(_)) => return None,
        Some(
            Panel::Admin(_)
            | Panel::Token(_)
            | Panel::MemberCard(_)
            | Panel::Music(_)
            | Panel::Group(_),
        )
        | None => {}
    }
    let bar = super::voice::bar(model, states)?;
    let on_call = model.call_shown(states);
    let label = VoiceLabel::VoiceVolume.text(model.lang());
    Some(CallBarView {
        volume: slider(model, Slider::VoiceVolume, label),
        place: (!on_call).then_some(bar.place),
        watching: (!on_call)
            .then(|| super::share::watching(model, states))
            .flatten(),
        video: watch::reminder(model, states),
    })
}

/// Neutral lines of the servers still in the list: my nickname changed
/// while I was offline (F283).
pub(super) fn nickname_notes(model: &AppModel) -> Vec<NicknameNoteView> {
    model
        .nickname_notes
        .iter()
        .filter(|(server, _)| model.slot(*server).is_some())
        .map(|(server, note)| NicknameNoteView {
            text: note.text(model.lang()).to_owned(),
            dismiss: Intent::Profile(ProfileIntent::DismissNicknameNote(*server)),
        })
        .collect()
}
