//! Fenêtre de messages chargée d'un canal (F32, F214), en logique pure :
//! une seule par canal, aux derniers messages ou détachée autour d'un
//! message ancien.
//!
//! Une page d'historique ne dit pas à quelle requête elle répond : la
//! fenêtre retient la seule page qu'elle attend (la dernière demandée) et
//! n'accepte qu'une page qui lui correspond. Une page en retard (requête
//! remplacée par un saut ou un retour aux derniers messages) est ignorée,
//! sauf si elle forme à elle seule une fenêtre valable pour la page
//! attendue (elle contient le message visé, ou va jusqu'au dernier message
//! du canal) : chaque page est une suite continue de messages, avec ses
//! deux bords. La fenêtre ne garde jamais deux morceaux séparés par un
//! trou.

use std::collections::{BTreeMap, BTreeSet};
#[cfg(any(feature = "share", test))]
use std::ops::Bound;

use disvoice_protocol::{ChatMessage, HistoryAnchor, HistoryState, MessageId, PinState};

/// Où se trouve la fenêtre dans l'historique du canal.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum WindowPlace {
    /// Elle contient les derniers messages : un message reçu s'y ajoute.
    #[default]
    Latest,
    /// Des messages plus récents existent hors d'elle : un message reçu
    /// n'y entre pas (il laisserait un trou), il ne compte que comme
    /// non-lu.
    Detached,
}

/// Page d'historique reçue : au plus 50 messages, du plus récent au plus
/// ancien, et ce qu'il reste de chaque côté.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Page<'a> {
    pub(crate) messages: &'a [ChatMessage],
    pub(crate) older: HistoryState,
    pub(crate) newer: HistoryState,
}

/// Messages chargés d'un canal.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct MessageWindow {
    /// Messages chargés, par identifiant croissant, sans trou.
    messages: BTreeMap<MessageId, ChatMessage>,
    /// Le début du canal a été atteint.
    start_reached: bool,
    place: WindowPlace,
    /// Page demandée et pas encore reçue.
    awaited: Option<HistoryAnchor>,
    /// Messages reçus en direct pendant que la fenêtre était détachée, donc
    /// hors d'elle : une page qui dit « plus rien après » mais finit avant
    /// eux ne rejoint pas les derniers messages (elle a été lue avant
    /// leur arrivée).
    beyond: BTreeSet<MessageId>,
    /// La fenêtre a reçu au moins une page : sans elle, les messages reçus
    /// en direct ne sont que la fin du canal, pas son historique.
    paged: bool,
}

impl MessageWindow {
    /// Messages chargés, du plus ancien au plus récent.
    pub(crate) fn messages(&self) -> impl Iterator<Item = &ChatMessage> {
        self.messages.values()
    }

    /// Message chargé.
    pub(crate) fn get(&self, id: MessageId) -> Option<&ChatMessage> {
        self.messages.get(&id)
    }

    /// Plus ancien message chargé.
    pub(crate) fn oldest(&self) -> Option<MessageId> {
        self.messages.keys().next().copied()
    }

    /// Plus récent message chargé.
    pub(crate) fn newest(&self) -> Option<MessageId> {
        self.messages.keys().next_back().copied()
    }

    /// Le début du canal est-il chargé ?
    pub(crate) fn start_reached(&self) -> bool {
        self.start_reached
    }

    /// Aux derniers messages ou détachée.
    #[cfg(any(feature = "share", test))]
    pub(crate) fn place(&self) -> WindowPlace {
        self.place
    }

    /// Page demandée et pas encore reçue.
    #[cfg(feature = "share")]
    pub(crate) fn awaited(&self) -> Option<HistoryAnchor> {
        self.awaited
    }

    /// A-t-elle reçu au moins une page ?
    #[cfg(any(feature = "share", test))]
    pub(crate) fn paged(&self) -> bool {
        self.paged
    }

    /// Premier message chargé après `id`.
    #[cfg(any(feature = "share", test))]
    pub(crate) fn first_after(&self, id: MessageId) -> Option<MessageId> {
        self.messages
            .range((Bound::Excluded(id), Bound::Unbounded))
            .next()
            .map(|(id, _)| *id)
    }

    /// Une page est demandée : c'est désormais la seule attendue. La
    /// fenêtre ne change qu'à son arrivée (un retour aux derniers messages
    /// qui échoue la laisse telle quelle).
    pub(crate) fn requested(&mut self, anchor: HistoryAnchor) {
        self.awaited = Some(anchor);
    }

    /// Page reçue : prise si elle répond à la page attendue, ignorée sinon.
    /// Rend `true` si elle est prise.
    pub(crate) fn received(&mut self, page: Page<'_>) -> bool {
        let Some(anchor) = self.awaited else {
            return false;
        };
        if !self.fits(anchor, &page) {
            return false;
        }
        self.awaited = None;
        self.paged = true;
        match anchor {
            HistoryAnchor::Latest if self.place == WindowPlace::Latest => self.join(&page),
            HistoryAnchor::Latest | HistoryAnchor::Around { .. } => self.replace(&page),
            HistoryAnchor::Before { .. } => {
                self.insert(page.messages);
                self.start_reached = page.older == HistoryState::Complete;
            }
            HistoryAnchor::After { .. } => {
                self.insert(page.messages);
                self.settle(page.newer);
            }
        }
        true
    }

    /// Place de la fenêtre après une page qui dit ce qu'il reste après
    /// elle : « plus rien » ne vaut que si aucun message reçu hors de la
    /// fenêtre n'est plus récent que sa fin.
    fn settle(&mut self, newer: HistoryState) {
        let missed = self
            .beyond
            .last()
            .is_some_and(|last| self.newest().is_none_or(|newest| *last > newest));
        self.place = match newer {
            HistoryState::Complete if !missed => {
                self.beyond.clear();
                WindowPlace::Latest
            }
            HistoryState::Complete | HistoryState::More => WindowPlace::Detached,
        };
    }

    /// La page répond-elle à `anchor` ? `before` et `after` ne sont que des
    /// bornes : leur message a pu être supprimé depuis la demande, la page
    /// touche alors le nouveau bord de la fenêtre.
    fn fits(&self, anchor: HistoryAnchor, page: &Page<'_>) -> bool {
        let mut ids = page.messages.iter().map(|message| message.id);
        match anchor {
            HistoryAnchor::Latest => page.newer == HistoryState::Complete,
            HistoryAnchor::Around { message_id } => ids.any(|id| id == message_id),
            HistoryAnchor::Before { message_id } => {
                self.oldest().is_none_or(|oldest| message_id <= oldest)
                    && ids.all(|id| id < message_id)
            }
            HistoryAnchor::After { message_id } => {
                self.place == WindowPlace::Detached
                    && self.newest().is_none_or(|newest| message_id >= newest)
                    && ids.all(|id| id > message_id)
            }
        }
    }

    /// Fenêtre remplacée par la page, placée d'après ses bords. Une
    /// fenêtre aux derniers messages garde ceux, reçus en direct, qui
    /// suivent une page allant jusqu'au bout.
    fn replace(&mut self, page: &Page<'_>) {
        let end = page.messages.iter().map(|message| message.id).max();
        let to_end = self.place == WindowPlace::Latest && page.newer == HistoryState::Complete;
        let kept = match end {
            Some(end) if to_end => self
                .messages
                .split_off(&end)
                .into_iter()
                .filter(|(id, _)| *id > end)
                .collect(),
            Some(_) | None => BTreeMap::new(),
        };
        self.messages = kept;
        self.insert(page.messages);
        self.start_reached = page.older == HistoryState::Complete;
        self.settle(page.newer);
    }

    /// Derniers messages joints à une fenêtre qui les touche déjà : le
    /// début du canal suit la page si elle descend plus bas que la fenêtre.
    fn join(&mut self, page: &Page<'_>) {
        let lowest = page.messages.iter().map(|message| message.id).min();
        if self
            .oldest()
            .is_none_or(|oldest| lowest.is_none_or(|lowest| lowest <= oldest))
        {
            self.start_reached = page.older == HistoryState::Complete;
        }
        self.insert(page.messages);
    }

    fn insert(&mut self, messages: &[ChatMessage]) {
        for message in messages {
            self.messages.insert(message.id, message.clone());
        }
    }

    /// Page plus ancienne demandée hors du gestionnaire (`Connection`) :
    /// ajoutée telle quelle.
    pub(crate) fn add_older(&mut self, messages: &[ChatMessage], older: HistoryState) {
        self.paged = true;
        self.insert(messages);
        self.start_reached = older == HistoryState::Complete;
    }

    /// Message reçu en direct : ajouté seulement aux derniers messages ;
    /// hors d'eux, il est retenu pour ne pas être manqué.
    pub(crate) fn created(&mut self, message: ChatMessage) {
        match self.place {
            WindowPlace::Latest => {
                self.messages.insert(message.id, message);
            }
            WindowPlace::Detached => {
                self.beyond.insert(message.id);
            }
        }
    }

    /// Message modifié : remplacé s'il est chargé.
    pub(crate) fn edited(&mut self, message: ChatMessage) {
        if let Some(known) = self.messages.get_mut(&message.id) {
            *known = message;
        }
    }

    /// Message épinglé ou désépinglé : sa marque suit, s'il est chargé.
    pub(crate) fn pin_changed(&mut self, id: MessageId, pin: PinState) {
        if let Some(known) = self.messages.get_mut(&id) {
            known.pin = pin;
        }
    }

    /// Change chaque message chargé (ligne du message cité, F212, F213).
    pub(crate) fn each_mut(&mut self, change: impl FnMut(&mut ChatMessage)) {
        self.messages.values_mut().for_each(change);
    }

    /// Message supprimé : retiré.
    pub(crate) fn deleted(&mut self, id: MessageId) {
        self.messages.remove(&id);
        self.beyond.remove(&id);
    }
}

#[cfg(test)]
mod tests;
