//! Saut à un message, retour aux derniers messages et pages plus récentes
//! (F214, F32) : ce que le fil du chat affiché demande au serveur. La
//! fenêtre de messages est celle de l'état du serveur ; le fil
//! ([`Thread`](super::super::thread::Thread)) dit où l'on en est.

use disvoice_protocol::{ChannelId, ErrorCode, HistoryAnchor, MessageId};

use super::super::command::{Command, Purpose};
use super::super::states::ServerStates;
use super::{AppModel, Pane};
use crate::i18n::{ChatText, ConnectionText, Translated};
use crate::servers::{RequestError, ServerId};
use crate::state::WindowPlace;

impl AppModel {
    /// Saute à un message d'un canal du serveur affiché (F214) : déjà
    /// chargé, le fil défile jusqu'à lui ; sinon la page qui l'entoure est
    /// demandée, et le fil reste où il est jusqu'à son arrivée.
    pub(super) fn jump_to_message(
        &mut self,
        channel: ChannelId,
        message: MessageId,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let Some(server) = self.selected() else {
            return Vec::new();
        };
        let Some(state) = states
            .state(server)
            .filter(|state| state.has_channel(channel))
        else {
            return Vec::new();
        };
        // Un saut en attente se remplace par une autre demande : sa page,
        // en retard, ne doit pas remplacer la fenêtre sous le nouveau saut.
        let loaded = state.is_loaded(channel, message) && self.thread.awaiting().is_none();
        let Some(slot) = self.slot_mut(server) else {
            return Vec::new();
        };
        if !loaded && !slot.is_online() {
            return Vec::new();
        }
        if slot.channel != Some(channel) || slot.pane != Pane::Chat {
            slot.show(channel, Pane::Chat);
        }
        if !loaded {
            // La page autour du message tient lieu de première page ; une
            // page plus ancienne ou plus récente en vol sera ignorée.
            slot.fetched.insert(channel);
            slot.loading.remove(&channel);
            // La fenêtre sera remplacée : les lignes d'épinglage (F219)
            // ne vont pas avec elle.
            self.side.pins.thread_changed();
        }
        let mut commands = self.settle_thread(states);
        if loaded {
            self.thread.show(message);
        } else {
            self.thread.await_target(message);
            let anchor = HistoryAnchor::Around {
                message_id: message,
            };
            commands.push(fetch(server, channel, anchor));
        }
        commands
    }

    /// « Revenir aux derniers messages » (F214).
    pub(super) fn back_to_latest(&mut self, states: &dyn ServerStates) -> Vec<Command> {
        match self.current() {
            Some((server, channel)) => self.return_to_latest(server, channel, states),
            None => Vec::new(),
        }
    }

    /// Le fil revient en bas, sans mise en évidence : bouton ou message
    /// envoyé (F214). Une fenêtre détachée, ou qui attend la page d'un
    /// saut, redemande les derniers messages ; sinon ce qui est affiché
    /// est lu.
    pub(super) fn return_to_latest(
        &mut self,
        server: ServerId,
        channel: ChannelId,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let awaiting = self.thread.awaiting().is_some();
        self.thread.back_to_latest();
        let Some(state) = states.state(server) else {
            return Vec::new();
        };
        if awaiting || state.window_place(channel) == WindowPlace::Detached {
            return self.refetch_latest(server, channel).into_iter().collect();
        }
        self.mark_current_read(server, channel, states)
    }

    /// Page suivante d'une fenêtre détachée (F32, F214).
    pub(super) fn load_newer(&mut self, states: &dyn ServerStates) -> Vec<Command> {
        let Some((server, channel)) = self.current() else {
            return Vec::new();
        };
        let Some(state) = states.state(server) else {
            return Vec::new();
        };
        let jumping = self.thread.awaiting().is_some();
        let Some(slot) = self.slot_mut(server) else {
            return Vec::new();
        };
        let busy = jumping || slot.loading.contains(&channel) || !slot.is_online();
        let newest = state.newest_loaded(channel);
        match newest {
            Some(message_id) if !busy && state.window_place(channel) == WindowPlace::Detached => {
                slot.loading.insert(channel);
                self.thread.newer_requested(message_id);
                vec![fetch(server, channel, HistoryAnchor::After { message_id })]
            }
            Some(_) | None => Vec::new(),
        }
    }

    /// Une page d'historique est arrivée : le chargement se termine, sauf
    /// si la fenêtre attend encore la page demandée (celle-ci, en retard,
    /// a été ignorée) ; le fil se place sur le message attendu, ou sur le
    /// début d'une page plus récente ; les messages vus sont lus (F35).
    pub(super) fn history_arrived(
        &mut self,
        server: ServerId,
        channel: ChannelId,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let Some(state) = states.state(server) else {
            return Vec::new();
        };
        let awaited = state.awaited_history(channel);
        if let Some(slot) = self.slot_mut(server)
            && awaited.is_none()
        {
            slot.loading.remove(&channel);
        }
        if self.thread.channel() == Some((server, channel)) {
            self.thread
                .page_arrived(|message| state.is_loaded(channel, message));
            if let Some(from) = self.thread.newer_from()
                && awaited != Some(HistoryAnchor::After { message_id: from })
            {
                self.thread
                    .newer_arrived(state.first_loaded_after(channel, from));
            }
        }
        self.mark_current_read(server, channel, states)
    }

    /// Requête refusée, hors partage d'écran : un saut (F214) ici, les
    /// épinglés dans `pins_refused`, une réponse dans `reply_failed`, le
    /// reste dans [`Self::request_failed`].
    pub(super) fn request_refused(
        &mut self,
        server: ServerId,
        purpose: Purpose,
        error: &RequestError,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        if let Purpose::Jump(channel, message) = purpose {
            let mut commands = self.jump_refused(server, (channel, message), error, states);
            // Un épinglé disparu ne reste pas dans la liste ouverte, un
            // résultat de recherche devenu illisible non plus (F224).
            if unreadable(error) {
                commands.extend(self.pins_outdated(server, channel));
                self.search_result_gone(server, message);
            }
            return commands;
        }
        if let Purpose::Reply(sent) = purpose {
            self.reply_failed(server, sent, error, states);
            return Vec::new();
        }
        if let Purpose::Pin(_) | Purpose::Pins(..) = purpose {
            return self.pins_refused(server, &purpose, error);
        }
        if let Purpose::Search(ticket) = purpose {
            return self.search_refused(ticket, error);
        }
        self.request_failed(server, purpose, error);
        Vec::new()
    }

    /// Saut refusé : le fil reste où il est, un message court le dit
    /// (F214). Un canal ouvert par ce saut, sans historique, reçoit ses
    /// derniers messages.
    fn jump_refused(
        &mut self,
        server: ServerId,
        (channel, message): (ChannelId, MessageId),
        error: &RequestError,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        if self.thread.channel() == Some((server, channel)) {
            self.thread.jump_failed(message);
        }
        let zone = self.zone;
        self.notice = Some(match error {
            unread if unreadable(unread) => {
                Translated::new(|lang| ChatText::JumpUnavailable.text(lang))
            }
            other => {
                let error = other.clone();
                Translated::new(move |lang| {
                    let reason = ConnectionText::Request(error.clone(), zone).text(lang);
                    ChatText::HistoryFailed(reason).text(lang)
                })
            }
        });
        let paged = states
            .state(server)
            .is_some_and(|state| state.history_paged(channel));
        if !paged && self.current() == Some((server, channel)) {
            self.refetch_latest(server, channel).into_iter().collect()
        } else {
            Vec::new()
        }
    }

    /// Les derniers messages d'un canal, à la place de sa fenêtre.
    pub(super) fn refetch_latest(
        &mut self,
        server: ServerId,
        channel: ChannelId,
    ) -> Option<Command> {
        let slot = self.slot_mut(server)?;
        if !slot.is_online() {
            return None;
        }
        slot.loading.insert(channel);
        slot.fetched.insert(channel);
        self.side.pins.thread_changed();
        Some(fetch(server, channel, HistoryAnchor::Latest))
    }
}

/// Refus d'un saut dont le message n'est plus lisible : supprimé, ou
/// canal devenu réservé (F224).
fn unreadable(error: &RequestError) -> bool {
    matches!(
        error,
        RequestError::Rejected(ErrorCode::NotFound | ErrorCode::Forbidden)
    )
}

/// Demande d'une page d'historique placée par `anchor`.
pub(super) fn fetch(server: ServerId, channel: ChannelId, anchor: HistoryAnchor) -> Command {
    Command::FetchHistory {
        server,
        channel,
        anchor,
    }
}
