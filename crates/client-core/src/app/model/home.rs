//! Accueil (F153, F167 à F171) : ouvrir le serveur d'une carte sur son
//! canal le plus actif, ouvrir le salon d'une mention, rejoindre un salon
//! vocal, déplier « On parle de vous », et la date de la dernière visite,
//! gardée dans `interface.json` pour la seule phrase du bonjour.
//! L'accueil lui-même s'affiche par la navigation (F164).

use disvoice_protocol::{ChannelId, Timestamp};

use super::super::command::Command;
use super::super::home;
use super::super::home::visit::{self, LastVisit};
use super::super::states::ServerStates;
use super::super::time::TimeZoneChoice;
use super::{AppModel, Pane, Screen};
use crate::servers::ServerId;

/// Ce que l'accueil retient entre deux écrans.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct HomeMemory {
    /// « Voir les {n} autres mentions » a été cliqué (F170) ; oublié en
    /// revenant à l'accueil.
    pub(crate) expanded: bool,
    /// Visite précédente, lue au lancement ; aucune au tout premier.
    previous_visit: Option<Timestamp>,
    /// Instant du lancement, d'où la visite précédente est vue.
    launched_at: Option<Timestamp>,
}

impl HomeMemory {
    /// Dernière visite, vue depuis le lancement (F167).
    pub(crate) fn last_visit(&self, zone: TimeZoneChoice) -> Option<LastVisit> {
        visit::last_visit(self.previous_visit?, self.launched_at?, zone)
    }
}

impl AppModel {
    /// Lancement à l'instant `now` (F167) : la visite précédente est gardée
    /// pour la phrase, et `now` devient la dernière visite enregistrée.
    pub(crate) fn visit_started(&mut self, now: Timestamp) -> Vec<Command> {
        self.home.previous_visit = self.interface.last_visit;
        self.home.launched_at = Some(now);
        self.visit_recorded(now)
    }

    /// Fermeture à l'instant `now` : elle devient la dernière visite.
    pub(crate) fn visit_recorded(&mut self, now: Timestamp) -> Vec<Command> {
        self.interface.last_visit = Some(now);
        vec![Command::SaveVisit(self.interface)]
    }

    /// Carte de l'accueil (F153) : le serveur s'ouvre sur son canal qui a
    /// le plus de mentions personnelles, puis `@tous`, puis de non-lus,
    /// puis le premier de la liste. Sans état connu (serveur déconnecté
    /// entre-temps) ou sans plus rien à lire, il s'ouvre comme depuis
    /// « Vos serveurs ».
    pub(super) fn open_home_card(
        &mut self,
        id: ServerId,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let Some(state) = states.state(id) else {
            return self.select_server(id, states);
        };
        let best = home::best_channel(home::channels_in_list_order(
            state,
            self.interface.reply_notice,
        ));
        let Some(slot) = self.slot_mut(id) else {
            return Vec::new();
        };
        if let Some(best) = best {
            slot.show(best, Pane::Chat);
        }
        self.select_server(id, states)
    }

    /// Entrée de « On parle de vous » (F170) : le serveur s'ouvre sur ce
    /// salon ; le salon mémorisé du serveur, quitté sans avoir été montré,
    /// n'est pas marqué comme lu.
    pub(super) fn open_home_channel(
        &mut self,
        id: ServerId,
        channel: ChannelId,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        self.remember_channel(id, channel, states);
        self.select_server(id, states)
    }

    /// « Rejoindre », « Rejoindre l'appel » ou « Revenir à l'appel » (F169,
    /// F171) : le serveur s'ouvre sur le salon vocal, rejoint s'il ne l'est
    /// pas déjà ; aucun salon texte n'est marqué comme lu au passage.
    pub(super) fn join_from_home(
        &mut self,
        id: ServerId,
        channel: ChannelId,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        if self.slot(id).is_none() {
            return Vec::new();
        }
        self.remember_channel(id, channel, states);
        if let Some(slot) = self
            .slot_mut(id)
            .filter(|slot| slot.channel == Some(channel))
        {
            slot.show(channel, Pane::Call);
        }
        self.screen = Screen::Server(id);
        self.ensure_channel(id, states);
        // `join_voice` montre le salon (historique, lu) puis le rejoint ;
        // déjà rejoint ou impossible à rejoindre, il est seulement montré.
        let joined = if states.active_voice() == Some((id, channel)) {
            Vec::new()
        } else {
            self.join_voice(channel, states)
        };
        if joined.is_empty() {
            self.refresh_current(states)
        } else {
            joined
        }
    }

    /// Salon à montrer à l'ouverture du serveur, s'il existe encore.
    fn remember_channel(&mut self, id: ServerId, channel: ChannelId, states: &dyn ServerStates) {
        let exists = states
            .state(id)
            .is_some_and(|state| state.has_channel(channel));
        if let Some(slot) = self.slot_mut(id).filter(|_| exists) {
            slot.show(channel, Pane::Chat);
        }
    }

    /// « Voir les {n} autres mentions » (F170).
    pub(super) fn show_all_mentions(&mut self) -> Vec<Command> {
        self.home.expanded = true;
        Vec::new()
    }
}
