//! Navigation on screen (F164 to F166, F182, F228): what the top row
//! carries, and the call bar, shown on every screen while in voice, except
//! on the settings page.

use super::super::intent::Slider;
use super::super::model::AppModel;
use super::super::panels::Panel;
use super::super::states::ServerStates;
use super::panels::slider;
use super::{MainView, SearchBarView, SliderView, search};
use crate::i18n::VoiceLabel;

/// Onglet de la barre du haut (F164).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavTab {
    /// « Accueil ».
    Home,
    /// « Vos serveurs ».
    Servers,
}

/// Barre d'appel (F166, F182). Micro, casque, partage et état de la
/// liaison sont ceux de [`super::AppView`] (`controls`, `share`, `voice`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallBarView {
    /// Volume des voix, de 0 à 100 % (F182).
    pub volume: SliderView,
    /// Hors de la vue d'appel : « salon / serveur » ; un clic transmet
    /// `Intent::OpenCall`, qui ramène à la vue d'appel (F166).
    pub place: Option<String>,
    /// Hors de la vue d'appel, un partage est regardé sans être montré
    /// ailleurs : « Vous regardez le partage de {pseudo} » (F185). Il
    /// continue, sans image.
    pub watching: Option<String>,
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

/// Barre d'appel : tant qu'on est en vocal, sauf sur la page de réglages
/// (F166). Hors de la vue d'appel (F181), chat du salon vocal compris
/// (F184), elle nomme le salon et le serveur, et le partage regardé
/// (F185).
pub(super) fn call_bar(model: &AppModel, states: &dyn ServerStates) -> Option<CallBarView> {
    match model.panel {
        Some(Panel::Settings(_)) => return None,
        Some(Panel::Admin(_) | Panel::Token(_) | Panel::User(_)) | None => {}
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
    })
}
