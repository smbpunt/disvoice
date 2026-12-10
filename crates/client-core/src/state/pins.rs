//! Liste des messages épinglés d'un canal (F218) et pages demandées au
//! serveur, en logique pure.
//!
//! La liste ne contient que ce que le serveur a rendu ou annoncé : `pins`
//! ne porte que les épinglés lisibles par le demandeur, et
//! `message_pinned` n'est envoyé qu'à ceux qui lisent le message (F55). Le
//! client n'y retire rien de lui-même.
//!
//! Une page `pins` ne dit pas à quelle demande elle répond. Le serveur
//! répond dans l'ordre des demandes d'une même connexion : [`PinRequests`]
//! retient les demandes en cours, dans cet ordre, pour rattacher chaque
//! page à la sienne, même quand la liste a été fermée ou rouverte entre
//! les deux, et même quand un refus arrive après la page suivante.

use std::collections::{BTreeMap, VecDeque};

use disvoice_protocol::{ChannelId, ChatMessage, HistoryState, MessageId, PinState};

/// Page d'épinglés demandée : `None` pour les plus récents, sinon ceux
/// d'avant ce message.
pub(crate) type PinCursor = Option<MessageId>;

/// Épinglés d'un canal, tels que le client les connaît.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PinList {
    /// Messages épinglés chargés, par identifiant.
    messages: BTreeMap<MessageId, ChatMessage>,
    /// La première page est arrivée.
    loaded: bool,
    /// Reste-t-il des épinglés plus anciens que le plus ancien chargé ?
    older: HistoryState,
}

impl Default for PinList {
    /// Liste vide, en attente de sa première page.
    fn default() -> Self {
        Self {
            messages: BTreeMap::new(),
            loaded: false,
            older: HistoryState::Complete,
        }
    }
}

/// Ce que demande un épinglage annoncé.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Pinned {
    /// Rien : la liste le montre déjà, ou une page à venir le contiendra.
    Nothing,
    /// Le message n'est pas connu : la liste est à redemander.
    Reload,
}

impl PinList {
    /// Épinglés chargés, du plus récent au plus ancien (F218).
    pub(crate) fn messages(&self) -> impl Iterator<Item = &ChatMessage> {
        self.messages.values().rev()
    }

    /// La première page est-elle arrivée ?
    pub(crate) fn loaded(&self) -> bool {
        self.loaded
    }

    /// Tous les chargés sont partis alors qu'il en reste de plus anciens :
    /// sans plus ancien chargé pour curseur, la liste est à redemander.
    pub(crate) fn exhausted(&self) -> bool {
        self.loaded && self.messages.is_empty() && self.older == HistoryState::More
    }

    /// Page suivante à demander, s'il reste des épinglés plus anciens.
    pub(crate) fn next_page(&self) -> Option<MessageId> {
        let oldest = self.messages.keys().next().copied()?;
        (self.loaded && self.older == HistoryState::More).then_some(oldest)
    }

    /// Page reçue en réponse à la demande `cursor` : la première remplace
    /// la liste, une suivante y ajoute les épinglés plus anciens que son
    /// curseur.
    pub(crate) fn page(
        &mut self,
        cursor: PinCursor,
        messages: &[ChatMessage],
        older: HistoryState,
    ) {
        match cursor {
            None => {
                self.messages.clear();
                self.loaded = true;
            }
            Some(_) if !self.loaded => return,
            Some(_) => {}
        }
        let kept = messages
            .iter()
            .filter(|message| cursor.is_none_or(|before| message.id < before));
        for message in kept {
            self.messages.insert(message.id, message.clone());
        }
        self.older = older;
    }

    /// Un message vient d'être épinglé : `known` est son contenu, s'il est
    /// chargé dans le fil. Plus ancien que les épinglés chargés quand il
    /// en reste, une page à venir le contiendra ; avant la première page,
    /// c'est au modèle de la redemander.
    pub(crate) fn pinned(&mut self, id: MessageId, known: Option<&ChatMessage>) -> Pinned {
        let later_page = self.older == HistoryState::More
            && self
                .messages
                .keys()
                .next()
                .is_some_and(|oldest| id < *oldest);
        if !self.loaded || later_page || self.messages.contains_key(&id) {
            return Pinned::Nothing;
        }
        match known {
            Some(message) => {
                let mut message = message.clone();
                message.pin = PinState::Pinned;
                self.messages.insert(id, message);
                Pinned::Nothing
            }
            None => Pinned::Reload,
        }
    }

    /// Message désépinglé ou supprimé : retiré (F219).
    pub(crate) fn removed(&mut self, id: MessageId) {
        self.messages.remove(&id);
    }

    /// Message modifié : son extrait suit le nouveau texte ; désépinglé
    /// entre-temps, il est retiré.
    pub(crate) fn edited(&mut self, message: &ChatMessage) {
        if !self.messages.contains_key(&message.id) {
            return;
        }
        match message.pin {
            PinState::Pinned => {
                self.messages.insert(message.id, message.clone());
            }
            PinState::Unpinned => self.removed(message.id),
        }
    }
}

/// Demande d'épinglés envoyée et pas encore répondue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Sent {
    channel: ChannelId,
    cursor: PinCursor,
    /// Une première page a été redemandée depuis : la réponse à celle-ci
    /// n'est plus à montrer.
    stale: bool,
}

/// Ce qu'est une page reçue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PinAnswer {
    /// Réponse à la demande `cursor`.
    Page(PinCursor),
    /// Réponse à une demande dépassée par une redemande : ignorée.
    Stale,
    /// Aucune demande n'attendait cette page : ignorée.
    Unexpected,
}

/// Ce que dit un refus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PinRefusal {
    /// La demande refusée attendait encore sa page.
    Known,
    /// Une page lui a été rattachée à tort, avant que le refus n'arrive :
    /// la liste est à redemander.
    Misread,
}

/// Demandes d'épinglés envoyées sur une connexion et pas encore
/// répondues, dans l'ordre d'envoi.
///
/// Le serveur répond dans l'ordre, mais un refus arrive par un autre
/// chemin que les pages, parfois après la page de la demande suivante.
/// Une page qui ne peut pas répondre à la plus ancienne demande de son
/// canal (un épinglé au moins aussi récent que son curseur) la fait tenir
/// pour refusée ; un refus qui ne trouve plus sa demande signale une page
/// mal rattachée. Rien ne reste en attente : chaque demande a sa page ou
/// son refus, et une coupure vide tout.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct PinRequests {
    queue: VecDeque<Sent>,
    /// Demandes tenues pour refusées avant que leur refus n'arrive.
    skipped: Vec<(ChannelId, PinCursor)>,
}

impl PinRequests {
    /// Demande envoyée. Une première page rend caduques les demandes
    /// précédentes du même canal.
    pub(crate) fn sent(&mut self, channel: ChannelId, cursor: PinCursor) {
        if cursor.is_none() {
            for sent in self.queue.iter_mut().filter(|sent| sent.channel == channel) {
                sent.stale = true;
            }
        }
        self.queue.push_back(Sent {
            channel,
            cursor,
            stale: false,
        });
    }

    /// Page reçue pour `channel`, dont le plus récent épinglé est
    /// `newest`. Les demandes plus anciennes d'autres canaux ont été
    /// refusées : elles sont oubliées.
    pub(crate) fn answered(&mut self, channel: ChannelId, newest: Option<MessageId>) -> PinAnswer {
        while let Some(index) = self.queue.iter().position(|sent| sent.channel == channel) {
            let Some(sent) = self.queue.drain(..=index).next_back() else {
                break;
            };
            let impossible = sent
                .cursor
                .is_some_and(|before| newest.is_some_and(|newest| newest >= before));
            if impossible {
                self.skipped.push((channel, sent.cursor));
            } else if sent.stale {
                return PinAnswer::Stale;
            } else {
                return PinAnswer::Page(sent.cursor);
            }
        }
        PinAnswer::Unexpected
    }

    /// Demande refusée par le serveur : elle n'aura pas de page.
    pub(crate) fn refused(&mut self, channel: ChannelId, cursor: PinCursor) -> PinRefusal {
        let key = (channel, cursor);
        if let Some(index) = self.skipped.iter().position(|skipped| *skipped == key) {
            self.skipped.remove(index);
            return PinRefusal::Known;
        }
        let found = self
            .queue
            .iter()
            .position(|sent| (sent.channel, sent.cursor) == key);
        if let Some(index) = found {
            self.queue.remove(index);
            return PinRefusal::Known;
        }
        // Sa page a été prise par une demande suivante, dont la réponse,
        // déjà rattachée, ne viendra plus.
        if let Some(index) = self.queue.iter().position(|sent| sent.channel == channel) {
            self.queue.remove(index);
        }
        PinRefusal::Misread
    }

    /// Une page est-elle attendue pour ce canal ?
    pub(crate) fn waiting(&self, channel: ChannelId) -> bool {
        self.queue.iter().any(|sent| sent.channel == channel)
    }
}

#[cfg(test)]
mod tests;
