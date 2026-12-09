//! Navigation à l'écran (F164 à F166, F182) : onglet ouvert de la barre du
//! haut, et barre d'appel, présente sur tous les écrans tant qu'on est en
//! vocal, sauf sur la page de réglages.

use super::super::intent::Slider;
use super::super::model::AppModel;
use super::super::panels::Panel;
use super::super::states::ServerStates;
use super::panels::slider;
use super::{MainView, SliderView};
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

/// Onglet ouvert : la barre du haut n'existe que hors d'un serveur (F164,
/// F165).
pub(super) fn tab(main: &MainView) -> Option<NavTab> {
    match main {
        MainView::Empty | MainView::Home(_) => Some(NavTab::Home),
        MainView::Servers(_) => Some(NavTab::Servers),
        MainView::Offline(_) | MainView::Server(_) => None,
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
