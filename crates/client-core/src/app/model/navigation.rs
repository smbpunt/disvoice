//! Navigation (F164 à F166) : l'écran affiché (accueil, « Vos serveurs »
//! ou un serveur), les onglets de la barre du haut, « ← Accueil » et le
//! retour à la vue d'appel depuis la barre d'appel.

use super::super::command::Command;
use super::super::states::ServerStates;
use super::AppModel;
use crate::servers::ServerId;

/// Écran affiché. Le client s'ouvre sur l'accueil (F164).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Screen {
    /// Onglet « Accueil », ou l'invitation à ajouter un serveur s'il n'y
    /// en a aucun.
    #[default]
    Home,
    /// Onglet « Vos serveurs ».
    Servers,
    /// Un serveur, seul à l'écran, sans la barre du haut (F165).
    Server(ServerId),
}

impl AppModel {
    /// Serveur affiché, s'il y en a un.
    pub(crate) fn selected(&self) -> Option<ServerId> {
        match self.screen {
            Screen::Server(id) => Some(id),
            Screen::Home | Screen::Servers => None,
        }
    }

    /// Onglet « Accueil » ou « ← Accueil » (F164, F165).
    pub(super) fn open_home(&mut self) -> Vec<Command> {
        self.screen = Screen::Home;
        Vec::new()
    }

    /// Onglet « Vos serveurs » (F164).
    pub(super) fn open_servers(&mut self) -> Vec<Command> {
        self.screen = Screen::Servers;
        Vec::new()
    }

    /// Ouvre ou ferme le menu sur le nom du serveur affiché, une fois son
    /// état connu (F65).
    pub(super) fn toggle_server_menu(&mut self, states: &dyn ServerStates) -> Vec<Command> {
        self.server_menu = match self.server_menu {
            Some(_) => None,
            None => self.selected().filter(|id| states.state(*id).is_some()),
        };
        Vec::new()
    }

    pub(super) fn dismiss_notice(&mut self) -> Vec<Command> {
        self.notice = None;
        Vec::new()
    }

    /// Clic sur le salon de la barre d'appel (F166) : le serveur du vocal
    /// s'affiche, sur son salon vocal.
    pub(super) fn open_call(&mut self, states: &dyn ServerStates) -> Vec<Command> {
        let Some((server, channel)) = states.active_voice() else {
            return Vec::new();
        };
        let Some(slot) = self.slot_mut(server) else {
            return Vec::new();
        };
        slot.channel = Some(channel);
        self.select_server(server, states)
    }
}
