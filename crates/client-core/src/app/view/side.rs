//! Colonne de droite d'un serveur (F183) : les membres en ligne, la liste
//! des épinglés du chat affiché (F218) ou les résultats d'une recherche
//! dans ce serveur (F222), un seul à la fois, selon l'état du modèle.

use super::super::model::{AppModel, Slot};
use super::pins::{self, PinsView};
use super::search::{self, SearchView};
use crate::state::ServerState;

/// Ce que montre la colonne de droite.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SideView {
    /// Les membres en ligne, [`ServerView::members`](super::ServerView::members).
    Members,
    /// La liste des épinglés du chat affiché.
    Pins(PinsView),
    /// Les résultats d'une recherche dans ce serveur.
    Search(SearchView),
}

/// Colonne de droite du serveur affiché : la liste des épinglés si elle
/// est ouverte sur son chat, les résultats d'une recherche lancée dans ce
/// serveur, sinon les membres.
pub(super) fn view(model: &AppModel, slot: &Slot, state: &ServerState) -> SideView {
    let chat = slot.channel.map(|channel| (slot.id, channel));
    if let Some(panel) = model.side.shown.pins()
        && Some(panel.place()) == chat
    {
        return SideView::Pins(pins::list(model, panel));
    }
    match model.side.shown.search() {
        Some(panel) if panel.server() == slot.id => {
            SideView::Search(search::list(model, panel, state))
        }
        Some(_) | None => SideView::Members,
    }
}
