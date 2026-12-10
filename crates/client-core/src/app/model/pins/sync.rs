//! Pages de la liste ouverte (F218) : rattachées à leur demande, et
//! redemandées quand ce qu'elles montrent a pu changer. Une seule
//! redemande est en route à la fois : un changement annoncé pendant
//! qu'une page est attendue la rend due, et elle part quand plus rien
//! n'est attendu pour le canal. Rien ne reste « en attente » : chaque
//! demande a sa page ou son refus, et une coupure les oublie toutes.

use disvoice_protocol::{ChannelId, ChatMessage, HistoryState};

use super::super::super::command::Command;
use super::super::super::states::ServerStates;
use super::super::AppModel;
use crate::servers::{RequestError, ServerId};
use crate::state::{PinAnswer, PinCursor, PinList, PinRefusal};

impl AppModel {
    /// Liste ouverte sur ce canal de ce serveur.
    pub(super) fn pin_list(
        &mut self,
        server: ServerId,
        channel: ChannelId,
    ) -> Option<&mut PinList> {
        let panel = self.side.shown.pins_mut()?;
        (panel.place() == (server, channel)).then_some(&mut panel.list)
    }

    /// Ce que montre la liste ouverte sur ce canal a pu changer : sa
    /// première page est redemandée, tout de suite si rien n'est en
    /// route, sinon quand ce qui l'est sera arrivé.
    pub(in super::super) fn pins_outdated(
        &mut self,
        server: ServerId,
        channel: ChannelId,
    ) -> Vec<Command> {
        let waiting = self.side.pins.waiting((server, channel));
        let Some(panel) = self.side.shown.pins_mut() else {
            return Vec::new();
        };
        if panel.place() != (server, channel) {
            return Vec::new();
        }
        if waiting {
            panel.reload_due = true;
            return Vec::new();
        }
        self.request_pins(None).into_iter().collect()
    }

    /// Plus rien en route pour la liste : la redemande due part, ou celle
    /// d'une liste vidée de ses chargés alors qu'il en reste de plus
    /// anciens.
    pub(super) fn pins_settled(&mut self, server: ServerId, channel: ChannelId) -> Vec<Command> {
        if self.side.pins.waiting((server, channel)) {
            return Vec::new();
        }
        let due = self
            .side
            .shown
            .pins()
            .filter(|panel| panel.place() == (server, channel))
            .is_some_and(|panel| panel.reload_due || panel.list.exhausted());
        if due {
            self.request_pins(None).into_iter().collect()
        } else {
            Vec::new()
        }
    }

    /// Page `pins` reçue : rattachée à sa demande, montrée si elle répond
    /// à la liste ouverte et n'est pas dépassée.
    pub(super) fn page_arrived(
        &mut self,
        server: ServerId,
        channel: ChannelId,
        (messages, older): (&[ChatMessage], HistoryState),
    ) -> Vec<Command> {
        let newest = messages.iter().map(|message| message.id).max();
        let answer = self
            .side
            .pins
            .requests
            .get_mut(&server)
            .map_or(PinAnswer::Unexpected, |requests| {
                requests.answered(channel, newest)
            });
        if let (PinAnswer::Page(cursor), Some(list)) = (answer, self.pin_list(server, channel)) {
            list.page(cursor, messages, older);
        }
        self.pins_settled(server, channel)
    }

    /// Page refusée. Seul un refus du serveur dit qu'aucune page ne
    /// viendra ; une coupure est suivie de son changement d'état, qui
    /// oublie toutes les demandes. Un refus arrivé après une page qui lui
    /// a été rattachée à tort fait redemander la liste.
    pub(super) fn page_refused(
        &mut self,
        server: ServerId,
        (channel, cursor): (ChannelId, PinCursor),
        error: &RequestError,
    ) -> Vec<Command> {
        let RequestError::Rejected(_) = error else {
            return Vec::new();
        };
        let refusal = self
            .side
            .pins
            .requests
            .get_mut(&server)
            .map(|requests| requests.refused(channel, cursor));
        let mut commands = match refusal {
            Some(PinRefusal::Misread) => self.pins_outdated(server, channel),
            Some(PinRefusal::Known) | None => Vec::new(),
        };
        commands.extend(self.pins_settled(server, channel));
        commands
    }

    /// Ce que la session voit a changé (vue rafraîchie, reconnexion) : la
    /// liste ouverte sur ce serveur est redemandée.
    pub(super) fn reload_pins(
        &mut self,
        server: ServerId,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let Some(panel) = self.side.shown.pins_mut() else {
            return Vec::new();
        };
        let (at, channel) = panel.place();
        if at != server {
            return Vec::new();
        }
        panel.history = states
            .state(server)
            .and_then(|state| state.channel_history(channel));
        self.pins_outdated(server, channel)
    }

    /// Nouvelle disposition : si le réglage d'historique du canal de la
    /// liste a changé, elle est redemandée.
    pub(super) fn history_mode_changed(
        &mut self,
        server: ServerId,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let Some(panel) = self.side.shown.pins() else {
            return Vec::new();
        };
        let (at, channel) = panel.place();
        let now = states
            .state(server)
            .and_then(|state| state.channel_history(channel));
        if at == server && now != panel.history {
            self.reload_pins(server, states)
        } else {
            Vec::new()
        }
    }
}
