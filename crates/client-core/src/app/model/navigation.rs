//! Navigation (F164 à F166) : l'écran affiché (accueil, « Vos serveurs »
//! ou un serveur), les onglets de la barre du haut, « ← Accueil » et le
//! retour à la vue d'appel depuis la barre d'appel ; dans un serveur, le
//! chat d'un salon ou la vue d'appel (F181, F184).

use disvoice_protocol::ChannelId;

use super::super::command::Command;
use super::super::states::ServerStates;
use super::{AppModel, Slot};
use crate::servers::{ServerId, VoiceStatus};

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

/// Ce que montre le centre d'un serveur quand son canal affiché est le
/// vocal où l'on est (F181, F184). Sur tout autre canal, c'est son chat.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Pane {
    /// Le chat du canal : un salon textuel cliqué, ou le chat d'un salon
    /// vocal ouvert par son lien ou par le bouton de la vue d'appel.
    #[default]
    Chat,
    /// La vue d'appel : le salon vocal cliqué, rejoint, ou retrouvé par la
    /// barre d'appel.
    Call,
}

impl Slot {
    /// Affiche `channel` sur ce serveur, en chat ou en vue d'appel.
    pub(crate) fn show(&mut self, channel: ChannelId, pane: Pane) {
        self.channel = Some(channel);
        self.pane = pane;
    }
}

impl AppModel {
    /// Le centre montre-t-il la vue d'appel (F181) ? Oui quand le serveur
    /// affiché l'est sur le salon vocal où l'on est (ou que l'on rejoint),
    /// sauf si son chat a été ouvert (F184). Le chat caché n'est alors pas
    /// marqué comme lu.
    pub(crate) fn call_shown(&self, states: &dyn ServerStates) -> bool {
        let Some(slot) = self.selected().and_then(|id| self.slot(id)) else {
            return false;
        };
        let Some(channel) = slot.channel else {
            return false;
        };
        let joining = self.voice_links.get(&slot.id) == Some(&VoiceStatus::Joining(channel));
        slot.pane == Pane::Call && (states.active_voice() == Some((slot.id, channel)) || joining)
    }

    /// Après chaque changement, la vue d'appel suit le vocal : déplacé par
    /// un admin (F110), elle montre le nouveau salon sans rien marquer lu ;
    /// hors du vocal du serveur (départ, refus, exclusion, vocal ailleurs),
    /// le serveur revient au chat, rafraîchi et marqué lu s'il est affiché.
    pub(super) fn follow_voice(&mut self, states: &dyn ServerStates) -> Vec<Command> {
        let active = states.active_voice();
        let selected = self.selected();
        let mut back = false;
        for slot in &mut self.slots {
            let Some(channel) = slot.channel.filter(|_| slot.pane == Pane::Call) else {
                continue;
            };
            if self.voice_links.get(&slot.id) == Some(&VoiceStatus::Joining(channel)) {
                continue;
            }
            match active.filter(|(server, _)| *server == slot.id) {
                Some((_, now)) => slot.show(now, Pane::Call),
                None => {
                    slot.pane = Pane::Chat;
                    back |= selected == Some(slot.id);
                }
            }
        }
        if back {
            self.refresh_current(states)
        } else {
            Vec::new()
        }
    }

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
        self.home.expanded = false;
        Vec::new()
    }

    /// Onglet « Vos serveurs » (F164).
    pub(super) fn open_servers(&mut self) -> Vec<Command> {
        self.screen = Screen::Servers;
        Vec::new()
    }

    pub(super) fn dismiss_notice(&mut self) -> Vec<Command> {
        self.notice = None;
        Vec::new()
    }

    /// Clic sur le salon de la barre d'appel (F166) : le serveur du vocal
    /// s'affiche, sur la vue d'appel de son salon vocal.
    pub(super) fn open_call(&mut self, states: &dyn ServerStates) -> Vec<Command> {
        let Some((server, channel)) = states.active_voice() else {
            return Vec::new();
        };
        let Some(slot) = self.slot_mut(server) else {
            return Vec::new();
        };
        slot.show(channel, Pane::Call);
        self.select_server(server, states)
    }

    /// Après une action ou un événement : si le canal affiché a changé, son
    /// brouillon est gardé et celui du nouveau canal repris.
    pub(super) fn shown_changed(&mut self, before: Option<(ServerId, ChannelId)>) {
        let after = self.current();
        if before == after {
            return;
        }
        self.reacting.forget();
        let parked = self.composer.park(&mut self.revisions);
        if let Some(before) = before
            && !parked.is_empty()
            && self.slot(before.0).is_some()
        {
            self.drafts.insert(before, parked);
        }
        let restored = after.and_then(|after| self.drafts.remove(&after));
        self.composer
            .unpark(restored.as_deref().unwrap_or_default(), &mut self.revisions);
    }
}
