//! Colonne de droite d'un serveur (F183) : ce qu'elle montre est un état
//! du modèle, les membres en ligne ou la liste des épinglés du chat
//! affiché (F218), un seul à la fois.

use disvoice_protocol::ChannelId;

use super::AppModel;
use super::pins::{PinMemory, PinsPanel};
use crate::servers::ServerId;

/// Colonne de droite et ce que le modèle suit des épinglés.
#[derive(Debug, Clone, Default)]
pub(crate) struct SideColumn {
    /// Ce que montre la colonne.
    pub(crate) shown: Side,
    /// Pages d'épinglés attendues et lignes d'épinglage (F218, F219).
    pub(crate) pins: PinMemory,
}

/// Ce que montre la colonne de droite.
#[derive(Debug, Clone, Default)]
pub(crate) enum Side {
    /// Les membres en ligne (F183).
    #[default]
    Members,
    /// La liste des épinglés d'un chat (F218).
    Pins(Box<PinsPanel>),
}

impl Side {
    /// Liste des épinglés ouverte.
    pub(crate) fn pins(&self) -> Option<&PinsPanel> {
        match self {
            Side::Pins(panel) => Some(panel),
            Side::Members => None,
        }
    }

    /// Liste des épinglés ouverte, à modifier.
    pub(super) fn pins_mut(&mut self) -> Option<&mut PinsPanel> {
        match self {
            Side::Pins(panel) => Some(panel),
            Side::Members => None,
        }
    }
}

impl AppModel {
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
            self.side.shown = Side::Members;
        }
        self.side.pins.thread_changed();
    }
}
