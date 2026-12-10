//! Le fil suit le chat réellement affiché (F214, F35) : un autre chat, ou
//! le même rouvert (après la vue d'appel, l'accueil ou une reconnexion),
//! repart en bas sur ses derniers messages ; la place du fil vient de ce
//! que l'interface rapporte.

use disvoice_protocol::ChannelId;

use super::super::command::Command;
use super::super::states::ServerStates;
use super::super::thread::ScrollReport;
use super::AppModel;
use crate::servers::ServerId;
use crate::state::{ServerState, WindowPlace};

impl AppModel {
    /// Chat affiché : le canal choisi du serveur affiché, sauf derrière la
    /// vue d'appel (même règle que la vue).
    pub(super) fn chat_shown(&self, states: &dyn ServerStates) -> Option<(ServerId, ChannelId)> {
        let (server, channel) = self.current()?;
        let in_call = states.active_voice().is_some_and(|(at, _)| at == server);
        if in_call && self.call_shown(states) {
            None
        } else {
            Some((server, channel))
        }
    }

    /// L'interface dit si le fil est en bas (F35) : en y arrivant, les
    /// derniers messages affichés sont lus. Un rapport périmé est ignoré.
    pub(super) fn thread_scrolled(
        &mut self,
        report: ScrollReport,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let Some((server, channel)) = self.thread.channel() else {
            return Vec::new();
        };
        if self.thread.scrolled(report) {
            self.mark_current_read(server, channel, states)
        } else {
            Vec::new()
        }
    }

    /// Le fil suit le chat affiché. Un canal quitté détaché, ou en attente
    /// d'un saut, redemande ses derniers messages : rouvert, il s'affiche
    /// toujours sur eux (F214). Le chat affiché repart en bas, sans mise
    /// en évidence.
    pub(super) fn settle_thread(&mut self, states: &dyn ServerStates) -> Vec<Command> {
        self.search_follows_server();
        let shown = self.chat_shown(states);
        if self.thread.channel() == shown {
            return Vec::new();
        }
        let commands = match self.thread.channel() {
            Some((server, channel)) => self.leave_thread(server, channel, states),
            None => None,
        };
        self.side_follows(shown);
        self.thread.reset(shown);
        commands.into_iter().collect()
    }

    fn leave_thread(
        &mut self,
        server: ServerId,
        channel: ChannelId,
        states: &dyn ServerStates,
    ) -> Option<Command> {
        let state = states.state(server)?;
        let known = state.has_channel(channel);
        let detached = self.thread.awaiting().is_some()
            || state.window_place(channel) == WindowPlace::Detached;
        if known && detached {
            self.refetch_latest(server, channel)
        } else {
            None
        }
    }

    /// Le canal affiché montre-t-il ses derniers messages, fil en bas
    /// (F35, F214) ? Seulement alors ce qui arrive est lu. Un fil pas
    /// encore suivi (canal qu'on vient d'ouvrir) est en bas.
    pub(super) fn sees_latest(
        &self,
        server: ServerId,
        channel: ChannelId,
        state: &ServerState,
    ) -> bool {
        let window = state.window_place(channel);
        if self.thread.channel() == Some((server, channel)) {
            self.thread.sees_latest(window)
        } else {
            window == WindowPlace::Latest
        }
    }

    /// L'état du serveur est reconstruit sans ses messages : ceux du canal
    /// affiché sont redemandés, et son fil repart en bas. Effet de bord :
    /// un changement de rôle ou d'accès ramène aussi en bas un fil
    /// détaché.
    pub(super) fn view_refreshed(
        &mut self,
        server: ServerId,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        if let Some(slot) = self.slot_mut(server) {
            slot.fetched.clear();
            slot.loading.clear();
        }
        self.forget_thread(server);
        self.layout_changed(server, states)
    }

    /// Ce que la session voit est remplacé (reconnexion, vue rafraîchie) :
    /// le fil de ce serveur repart des derniers messages.
    pub(super) fn forget_thread(&mut self, server: ServerId) {
        self.reacting.forget_server(server);
        if self.thread.channel().is_some_and(|(at, _)| at == server) {
            self.thread.forget();
        }
    }
}
