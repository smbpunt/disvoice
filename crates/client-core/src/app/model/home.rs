//! Accueil (F150, F153) : l'afficher, et ouvrir le serveur d'une carte sur
//! son canal le plus actif.

use super::super::command::Command;
use super::super::home;
use super::super::states::ServerStates;
use super::AppModel;
use crate::servers::ServerId;

impl AppModel {
    /// Icône « Accueil » (F150) : plus aucun serveur n'est affiché.
    pub(super) fn open_home(&mut self) -> Vec<Command> {
        self.selected = None;
        Vec::new()
    }

    /// Carte de l'accueil (F153) : le serveur s'ouvre sur son canal qui a
    /// le plus de mentions personnelles, puis `@tous`, puis de non-lus,
    /// puis le premier de la liste. Sans état connu (serveur déconnecté
    /// entre-temps) ou sans plus rien à lire, il s'ouvre comme depuis la
    /// barre.
    pub(super) fn open_home_card(
        &mut self,
        id: ServerId,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let Some(state) = states.state(id) else {
            return self.select_server(id, states);
        };
        let best = home::best_channel(home::channels_in_list_order(state));
        let Some(slot) = self.slot_mut(id) else {
            return Vec::new();
        };
        if best.is_some() {
            slot.channel = best;
        }
        self.select_server(id, states)
    }
}
