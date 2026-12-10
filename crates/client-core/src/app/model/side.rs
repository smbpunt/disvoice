//! Colonne de droite d'un serveur (F183) : ce qu'elle montre est un état
//! du modèle, les membres en ligne, la liste des épinglés du chat affiché
//! (F218) ou les résultats d'une recherche (F222), un seul à la fois.

use disvoice_protocol::ChannelId;

use super::AppModel;
use super::pins::{PinMemory, PinsPanel};
use super::search::{SearchMemory, SearchPanel};
use crate::servers::ServerId;

/// Colonne de droite et ce que le modèle suit des épinglés et de la
/// recherche.
#[derive(Debug, Clone, Default)]
pub(crate) struct SideColumn {
    /// Ce que montre la colonne.
    pub(crate) shown: Side,
    /// Pages d'épinglés attendues et lignes d'épinglage (F218, F219).
    pub(crate) pins: PinMemory,
    /// Barre de recherche et demandes de résultats en route (F220).
    pub(crate) search: SearchMemory,
}

/// Ce que montre la colonne de droite.
#[derive(Debug, Clone, Default)]
pub(crate) enum Side {
    /// Les membres en ligne (F183).
    #[default]
    Members,
    /// La liste des épinglés d'un chat (F218).
    Pins(Box<PinsPanel>),
    /// Les résultats d'une recherche dans un serveur (F222).
    Search(Box<SearchPanel>),
}

impl Side {
    /// Liste des épinglés ouverte.
    pub(crate) fn pins(&self) -> Option<&PinsPanel> {
        match self {
            Side::Pins(panel) => Some(panel),
            Side::Members | Side::Search(_) => None,
        }
    }

    /// Liste des épinglés ouverte, à modifier.
    pub(super) fn pins_mut(&mut self) -> Option<&mut PinsPanel> {
        match self {
            Side::Pins(panel) => Some(panel),
            Side::Members | Side::Search(_) => None,
        }
    }

    /// Recherche ouverte.
    pub(crate) fn search(&self) -> Option<&SearchPanel> {
        match self {
            Side::Search(panel) => Some(panel),
            Side::Members | Side::Pins(_) => None,
        }
    }

    /// Recherche ouverte, à modifier.
    pub(super) fn search_mut(&mut self) -> Option<&mut SearchPanel> {
        match self {
            Side::Search(panel) => Some(panel),
            Side::Members | Side::Pins(_) => None,
        }
    }
}

impl AppModel {
    /// Montre `side` dans la colonne. Des résultats de recherche qui
    /// disparaissent ainsi emportent le texte de la barre et la portée
    /// choisie (F220).
    pub(super) fn show_side(&mut self, side: Side) {
        if self.side.shown.search().is_some() && side.search().is_none() {
            self.search_closed();
        }
        self.side.shown = side;
    }

    /// Le fil passe à un autre chat (autre canal, autre serveur, vue
    /// d'appel), ou au même rechargé (reconnexion, vue rafraîchie) : la
    /// liste des épinglés d'un autre chat se ferme et la colonne revient
    /// aux membres (F218). Les lignes d'épinglage du fil disparaissent
    /// avec lui (F219).
    pub(super) fn side_follows(&mut self, shown: Option<(ServerId, ChannelId)>) {
        if self
            .side
            .shown
            .pins()
            .is_some_and(|panel| Some(panel.place()) != shown)
        {
            self.show_side(Side::Members);
        }
        self.side.pins.thread_changed();
    }

    /// Les résultats d'une recherche restent tant qu'on ne passe pas à un
    /// autre serveur (F222), quoi que celui-ci montre (chat, vue d'appel,
    /// hors ligne). The bar belongs to the server it was typed in: another
    /// server gets it empty, even with no results shown (F220).
    pub(super) fn search_follows_server(&mut self) {
        let other = self.selected();
        if self
            .side
            .shown
            .search()
            .is_some_and(|panel| other.is_some_and(|server| server != panel.server()))
        {
            self.show_side(Side::Members);
        }
        self.search_bar_follows(other);
    }
}
