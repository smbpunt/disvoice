//! Résultats d'une recherche (F222, F224) et demandes en cours, en logique
//! pure.
//!
//! Les résultats ne contiennent que ce que le serveur a rendu : il ne rend
//! jamais un message que le demandeur ne peut pas lire (F223). Le client
//! n'y retire que ce que le serveur lui dit de retirer (message supprimé,
//! modifié au point de ne plus correspondre).
//!
//! Une page `search_results` ne dit pas à quelle demande elle répond. Le
//! client n'a donc jamais plus d'une demande en route : une nouvelle
//! recherche lancée pendant qu'une page est attendue attend son tour
//! ([`SearchRequests`]), et la page en retard, rattachée à la demande
//! qu'elle sert, n'est pas montrée. Une page, un refus ou une coupure
//! termine la demande en route : rien ne reste « en recherche » sans fin.

use std::collections::BTreeMap;

use disvoice_protocol::{ChatMessage, HistoryState, MessageId};
use disvoice_text::Query;

use crate::servers::ServerId;

/// Résultats reçus d'une recherche, du plus récent au plus ancien.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SearchList {
    /// Résultats, par identifiant.
    messages: BTreeMap<MessageId, ChatMessage>,
    /// Plus ancien résultat reçu, même retiré depuis : borne de la page
    /// suivante (`before`).
    oldest: Option<MessageId>,
    /// La première page est arrivée.
    loaded: bool,
    /// Reste-t-il des résultats plus anciens que `oldest` ?
    older: HistoryState,
}

impl Default for SearchList {
    /// Liste vide, en attente de sa première page.
    fn default() -> Self {
        Self {
            messages: BTreeMap::new(),
            oldest: None,
            loaded: false,
            older: HistoryState::Complete,
        }
    }
}

/// Page demandée : `None` pour les plus récents, sinon les résultats plus
/// anciens que ce message.
pub(crate) type SearchCursor = Option<MessageId>;

impl SearchList {
    /// Résultats, du plus récent au plus ancien (F222).
    pub(crate) fn messages(&self) -> impl Iterator<Item = &ChatMessage> {
        self.messages.values().rev()
    }

    /// La première page est-elle arrivée ?
    pub(crate) fn loaded(&self) -> bool {
        self.loaded
    }

    /// Borne de la page suivante, s'il reste des résultats plus anciens :
    /// le plus ancien résultat reçu (« Voir plus de résultats »).
    pub(crate) fn next_page(&self) -> Option<MessageId> {
        let oldest = self.oldest?;
        (self.loaded && self.older == HistoryState::More).then_some(oldest)
    }

    /// Page reçue en réponse à la demande `cursor` : la première remplace
    /// la liste ; une suivante n'y ajoute que les résultats plus anciens
    /// que son curseur, sans doublon.
    pub(crate) fn page(
        &mut self,
        cursor: SearchCursor,
        messages: &[ChatMessage],
        older: HistoryState,
    ) {
        match cursor {
            None => *self = Self::default(),
            Some(_) if !self.loaded => return,
            Some(_) => {}
        }
        self.loaded = true;
        let kept = messages
            .iter()
            .filter(|message| cursor.is_none_or(|before| message.id < before));
        for message in kept {
            self.oldest = Some(
                self.oldest
                    .map_or(message.id, |oldest| oldest.min(message.id)),
            );
            self.messages.insert(message.id, message.clone());
        }
        self.older = older;
    }

    /// Message supprimé : il disparaît des résultats (F224).
    pub(crate) fn removed(&mut self, id: MessageId) {
        self.messages.remove(&id);
    }

    /// Message modifié : un résultat affiché montre le nouveau texte s'il
    /// correspond encore à la recherche, et disparaît sinon (F224). La
    /// règle est celle de `crates/text` ([`Query::matches`]), la même que
    /// celle du serveur.
    pub(crate) fn edited(&mut self, message: &ChatMessage, query: &Query) {
        if !self.messages.contains_key(&message.id) {
            return;
        }
        if query.matches(message.body.as_str()) {
            self.messages.insert(message.id, message.clone());
        } else {
            self.removed(message.id);
        }
    }
}

/// Une demande de page : la recherche qu'elle sert, son numéro et son
/// curseur.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SearchRequest {
    /// Connexion qui la porte.
    pub(crate) server: ServerId,
    /// Recherche servie : une nouvelle recherche rend caduques les pages
    /// des précédentes.
    pub(crate) search: u64,
    /// Numéro de la demande, propre à chacune : un refus nomme sa demande.
    pub(crate) ticket: u64,
    /// Page demandée.
    pub(crate) cursor: SearchCursor,
}

/// Demande en route et demande qui attend son tour.
///
/// Une seule demande est en route : la page qui arrive est la sienne. Une
/// demande faite entre-temps attend que la première ait sa page, son refus
/// ou sa coupure ; une plus récente la remplace.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct SearchRequests {
    sent: Option<SearchRequest>,
    queued: Option<SearchRequest>,
}

impl SearchRequests {
    /// Une demande est prête : partie tout de suite si rien n'est en
    /// route (rendue pour être envoyée), sinon gardée pour plus tard, à la
    /// place de celle qui attendait.
    pub(crate) fn submit(&mut self, request: SearchRequest) -> Option<SearchRequest> {
        if self.sent.is_some() {
            self.queued = Some(request);
            return None;
        }
        self.sent = Some(request);
        Some(request)
    }

    /// Page reçue de `server` : la demande en route qu'elle termine, si
    /// elle venait de cette connexion.
    pub(crate) fn answered(&mut self, server: ServerId) -> Option<SearchRequest> {
        self.sent.take_if(|request| request.server == server)
    }

    /// Refus de la demande `ticket` : la demande en route qu'il termine,
    /// s'il la nomme. Un refus d'une demande déjà oubliée (coupure) est
    /// ignoré.
    pub(crate) fn refused(&mut self, ticket: u64) -> Option<SearchRequest> {
        self.sent.take_if(|request| request.ticket == ticket)
    }

    /// Connexion perdue : ses demandes, en route ou en attente, n'auront
    /// pas de page. Rend celle qui était en route.
    pub(crate) fn lost(&mut self, server: ServerId) -> Option<SearchRequest> {
        self.queued.take_if(|request| request.server == server);
        self.sent.take_if(|request| request.server == server)
    }

    /// La recherche est fermée : la demande qui attendait ne part plus.
    /// Celle en route aura sa page, ignorée.
    pub(crate) fn drop_queued(&mut self) {
        self.queued = None;
    }

    /// Plus rien en route : la demande qui attendait part (rendue pour être
    /// envoyée).
    pub(crate) fn next(&mut self) -> Option<SearchRequest> {
        if self.sent.is_some() {
            return None;
        }
        self.sent = self.queued.take();
        self.sent
    }
}

#[cfg(test)]
mod tests;
