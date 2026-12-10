//! Pages de résultats demandées au serveur, une à la fois (F222) : une
//! page `search_results` ne dit pas à quelle demande elle répond, elle
//! est donc rattachée à la seule demande en route. Une demande faite
//! entre-temps attend son tour, et part quand la précédente a sa page,
//! son refus ou sa coupure. Chaque demande finit ainsi : jamais de
//! « Recherche… » sans fin.

use disvoice_protocol::{ChatMessage, ClientMessage, HistoryState};

use super::super::super::command::{Command, Purpose};
use super::super::{AppModel, Slot};
use super::Fetch;
use crate::servers::{RequestError, ServerId};
use crate::state::search::{SearchCursor, SearchRequest};

impl AppModel {
    /// Demande une page de la recherche ouverte : tout de suite si rien
    /// n'est en route, sinon à son tour. Hors ligne, la recherche échoue
    /// et « Réessayer » la redemandera.
    pub(super) fn request_results(&mut self, cursor: SearchCursor) -> Vec<Command> {
        let Some(server) = self.side.shown.search().map(|panel| panel.server) else {
            return Vec::new();
        };
        let online = self.slot(server).is_some_and(Slot::is_online);
        let ticket = self.side.search.tickets + 1;
        let Some(running) = self.running_on(server) else {
            return Vec::new();
        };
        if !online {
            running.fetch = Fetch::Failed(RequestError::NotConnected);
            return Vec::new();
        }
        running.fetch = Fetch::Waiting;
        let request = SearchRequest {
            server,
            search: running.search,
            ticket,
            cursor,
        };
        self.side.search.tickets = ticket;
        match self.side.search.requests.submit(request) {
            Some(sent) => self.send_or_drop(sent),
            None => Vec::new(),
        }
    }

    /// La demande en route est finie : celle qui attendait part, si sa
    /// recherche est toujours ouverte.
    pub(super) fn next_results(&mut self) -> Vec<Command> {
        while let Some(sent) = self.side.search.requests.next() {
            let commands = self.send_or_drop(sent);
            if !commands.is_empty() {
                return commands;
            }
        }
        Vec::new()
    }

    /// Commande d'une demande qui vient de passer en route ; si sa
    /// recherche n'est plus ouverte, elle est oubliée sans partir.
    fn send_or_drop(&mut self, request: SearchRequest) -> Vec<Command> {
        let message = self
            .side
            .shown
            .search()
            .filter(|panel| panel.server == request.server)
            .and_then(|panel| panel.lookup.sent())
            .filter(|running| running.serves(&request))
            .map(|running| ClientMessage::SearchMessages {
                scope: running.scope,
                query: running.query.clone(),
                before: request.cursor,
            });
        match message {
            Some(message) => vec![Command::Request {
                server: request.server,
                message,
                purpose: Purpose::Search(request.ticket),
            }],
            None => {
                self.side.search.requests.refused(request.ticket);
                Vec::new()
            }
        }
    }

    /// Page `search_results` reçue : celle de la demande en route de ce
    /// serveur, montrée si elle sert la recherche ouverte.
    pub(super) fn results_arrived(
        &mut self,
        server: ServerId,
        (messages, older): (&[ChatMessage], HistoryState),
    ) -> Vec<Command> {
        if let Some(request) = self.side.search.requests.answered(server)
            && let Some(running) = self.running_on(server)
            && running.serves(&request)
        {
            running.list.page(request.cursor, messages, older);
            running.fetch = Fetch::Settled;
        }
        self.next_results()
    }

    /// Demande refusée, ou partie sans réponse (connexion coupée) : la
    /// recherche ouverte dit pourquoi, et « Réessayer » la redemande. Un
    /// refus d'une demande déjà oubliée est ignoré.
    pub(in super::super) fn search_refused(
        &mut self,
        ticket: u64,
        error: &RequestError,
    ) -> Vec<Command> {
        let Some(request) = self.side.search.requests.refused(ticket) else {
            return Vec::new();
        };
        if let Some(running) = self.running_on(request.server)
            && running.serves(&request)
        {
            running.fetch = Fetch::Failed(error.clone());
        }
        self.next_results()
    }

    /// Connexion perdue : ses demandes n'auront pas de page, la recherche
    /// ouverte sur ce serveur échoue si elle en attendait une.
    pub(super) fn results_lost(&mut self, server: ServerId) -> Vec<Command> {
        self.side.search.requests.lost(server);
        if let Some(running) = self.running_on(server)
            && running.fetch == Fetch::Waiting
        {
            running.fetch = Fetch::Failed(RequestError::Interrupted);
        }
        self.next_results()
    }
}
