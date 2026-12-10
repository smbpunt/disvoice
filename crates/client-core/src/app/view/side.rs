//! Colonne de droite d'un serveur (F183) : les membres en ligne, ou la
//! liste des épinglés du chat affiché (F218), un seul à la fois, selon
//! l'état du modèle.

use super::super::model::{AppModel, Slot};
use super::pins::{self, PinsView};

/// Ce que montre la colonne de droite.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SideView {
    /// Les membres en ligne, [`ServerView::members`](super::ServerView::members).
    Members,
    /// La liste des épinglés du chat affiché.
    Pins(PinsView),
}

/// Colonne de droite du serveur affiché : la liste des épinglés si elle
/// est ouverte sur son chat, sinon les membres.
pub(super) fn view(model: &AppModel, slot: &Slot) -> SideView {
    match model.side.shown.pins() {
        Some(panel) if Some(panel.place()) == slot.channel.map(|channel| (slot.id, channel)) => {
            SideView::Pins(pins::list(model, panel))
        }
        Some(_) | None => SideView::Members,
    }
}
