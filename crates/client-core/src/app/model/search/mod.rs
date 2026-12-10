//! Recherche (F220 à F224), côté modèle : barre de la rangée du haut
//! (texte et portée), résultats ouverts dans la colonne de droite, pages
//! demandées une à une. Ce qui est lisible est décidé par le serveur : la
//! liste ne montre que ce qu'il rend, et ne retire que ce qu'il annonce
//! supprimé, modifié, ou devenu illisible (saut refusé, disposition
//! changée : la recherche est alors relancée).

mod events;
mod excerpts;
mod requests;

use disvoice_protocol::{ChannelId, HistoryMode, MessageId, SearchQuery, SearchScope};
use disvoice_text::Query;

use super::super::command::Command;
use super::super::field_text::FieldText;
use super::super::intent::{SearchIntent, SearchScopeChoice};
use super::super::states::ServerStates;
use super::AppModel;
use super::side::Side;
use crate::servers::{RequestError, ServerId};
use crate::state::ServerState;
use crate::state::search::{SearchList, SearchRequest, SearchRequests};
use excerpts::SearchExcerpts;

/// Barre de recherche et demandes en route, hors des résultats ouverts.
#[derive(Debug, Clone, Default)]
pub(crate) struct SearchMemory {
    /// Texte de la barre (F220).
    pub(crate) bar: FieldText,
    /// Server shown when the bar was last followed: the bar is emptied
    /// when another one is shown.
    bar_server: Option<ServerId>,
    /// Portée choisie pour la recherche suivante ; « Ce canal » par
    /// défaut (F220).
    pub(crate) scope: SearchScopeChoice,
    /// Demande en route et demande qui attend son tour.
    requests: SearchRequests,
    /// Numéro de la dernière recherche lancée.
    searches: u64,
    /// Numéro de la dernière demande de page.
    tickets: u64,
    /// Fermetures de la recherche : chacune rend le focus à la zone
    /// d'écriture.
    closes: u64,
}

impl SearchMemory {
    /// Nombre de fermetures de la recherche, numéro du focus de la zone
    /// d'écriture.
    pub(crate) fn closes(&self) -> u64 {
        self.closes
    }
}

/// Recherche ouverte dans la colonne de droite (F222).
#[derive(Debug, Clone)]
pub(crate) struct SearchPanel {
    server: ServerId,
    pub(crate) lookup: Lookup,
}

impl SearchPanel {
    /// Serveur où la recherche a été lancée.
    pub(crate) fn server(&self) -> ServerId {
        self.server
    }
}

/// Ce que la recherche ouverte a donné.
#[derive(Debug, Clone)]
pub(crate) enum Lookup {
    /// Aucun mot d'au moins deux caractères : rien n'est envoyé (F221).
    TooShort,
    /// Recherche envoyée, et ses résultats.
    Sent(Box<Running>),
}

impl Lookup {
    /// Recherche envoyée, s'il y en a une.
    fn sent(&self) -> Option<&Running> {
        match self {
            Self::Sent(running) => Some(running),
            Self::TooShort => None,
        }
    }

    /// Recherche envoyée, à modifier.
    fn sent_mut(&mut self) -> Option<&mut Running> {
        match self {
            Self::Sent(running) => Some(running),
            Self::TooShort => None,
        }
    }
}

/// Recherche envoyée au serveur et ses résultats.
#[derive(Debug, Clone)]
pub(crate) struct Running {
    scope: SearchScope,
    query: SearchQuery,
    /// Mots cherchés, pour suivre un résultat modifié (F224) et mettre
    /// les mots trouvés en évidence (F222) par la règle de `crates/text`.
    pub(crate) words: Query,
    /// Numéro de la recherche : une page d'une recherche plus ancienne
    /// n'est pas montrée.
    search: u64,
    pub(crate) list: SearchList,
    pub(crate) fetch: Fetch,
    /// Canaux du serveur et leur réglage d'historique à la dernière
    /// demande : s'ils changent, ce que le lecteur peut lire a pu changer.
    layout: Vec<(ChannelId, HistoryMode)>,
    pub(crate) excerpts: SearchExcerpts,
}

impl Running {
    /// Cette demande de page sert-elle cette recherche ?
    fn serves(&self, request: &SearchRequest) -> bool {
        self.search == request.search
    }
}

/// Où en est la dernière page demandée.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Fetch {
    /// Demandée, en route ou en attente de son tour.
    Waiting,
    /// Arrivée.
    Settled,
    /// Refusée ou perdue : « Réessayer » la redemande.
    Failed(RequestError),
}

impl AppModel {
    /// Action sur la recherche (F220, F222).
    pub(super) fn search_intent(
        &mut self,
        action: SearchIntent,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        match action {
            SearchIntent::Scope(choice) => self.change_scope(choice, states),
            SearchIntent::Launch => {
                let text = self.side.search.bar.text().to_owned();
                self.launch_search(&text, states)
            }
            SearchIntent::More => self.more_results(),
            SearchIntent::Retry => self.retry_search(),
            // Échap dans la barre ferme d'abord le sélecteur d'emojis
            // ouvert par-dessus (F206), comme partout ailleurs.
            SearchIntent::Close if self.reacting.close_picker() => Vec::new(),
            SearchIntent::Close => {
                self.close_search();
                Vec::new()
            }
        }
    }

    /// Choice of scope at the top of the results (F220): the search shown
    /// is relaunched at once with the new scope, from its first page; a
    /// page still on its way will be ignored. Without a sent search
    /// shown, the scope changes for the next one and nothing is sent; with
    /// the same scope, or without a shown channel to relaunch in, nothing
    /// changes: the chip never tells a scope its results do not have.
    fn change_scope(
        &mut self,
        choice: SearchScopeChoice,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        if self.side.search.scope == choice {
            return Vec::new();
        }
        let Some(text) = self
            .running()
            .map(|running| running.query.as_str().to_owned())
        else {
            self.side.search.scope = choice;
            return Vec::new();
        };
        if self.current().is_none() {
            return Vec::new();
        }
        self.side.search.scope = choice;
        self.launch_search(&text, states)
    }

    /// Enter in the bar (or a scope change): the search for `text` opens in
    /// the right column, in place of the members or the pins. Empty text:
    /// nothing opens. Without a word of at least two characters, nothing
    /// is sent (F221). « Ce canal » means the shown channel (F222).
    fn launch_search(&mut self, text: &str, states: &dyn ServerStates) -> Vec<Command> {
        let Some((server, channel)) = self.current() else {
            return Vec::new();
        };
        if text.trim().is_empty() {
            return Vec::new();
        }
        let words = Query::new(text);
        let query = SearchQuery::new(text).ok().filter(|_| !words.is_empty());
        self.side.search.requests.drop_queued();
        let Some(query) = query else {
            self.show_side(Side::Search(Box::new(SearchPanel {
                server,
                lookup: Lookup::TooShort,
            })));
            return Vec::new();
        };
        let scope = match self.side.search.scope {
            SearchScopeChoice::Channel => SearchScope::Channel {
                channel_id: channel,
            },
            SearchScopeChoice::Server => SearchScope::Server,
        };
        self.side.search.searches += 1;
        let running = Running {
            scope,
            query,
            words,
            search: self.side.search.searches,
            list: SearchList::default(),
            fetch: Fetch::Waiting,
            layout: states.state(server).map(layout).unwrap_or_default(),
            excerpts: SearchExcerpts::default(),
        };
        self.show_side(Side::Search(Box::new(SearchPanel {
            server,
            lookup: Lookup::Sent(Box::new(running)),
        })));
        self.request_results(None)
    }

    /// « Voir plus de résultats » : les résultats plus anciens que le
    /// dernier reçu (F222), une fois la page précédente arrivée.
    fn more_results(&mut self) -> Vec<Command> {
        let next = self
            .running()
            .filter(|running| running.fetch == Fetch::Settled)
            .and_then(|running| running.list.next_page());
        match next {
            Some(oldest) => self.request_results(Some(oldest)),
            None => Vec::new(),
        }
    }

    /// « Réessayer » : la page refusée ou perdue est redemandée, la
    /// première si aucune n'est arrivée.
    fn retry_search(&mut self) -> Vec<Command> {
        let Some(running) = self.running() else {
            return Vec::new();
        };
        if !matches!(running.fetch, Fetch::Failed(_)) {
            return Vec::new();
        }
        let cursor = if running.list.loaded() {
            running.list.next_page()
        } else {
            None
        };
        self.request_results(cursor)
    }

    /// Ferme la recherche : la colonne revient aux membres, la barre se
    /// vide et reprend « Ce canal », la zone d'écriture reprend le focus.
    /// Une page encore en route sera ignorée.
    fn close_search(&mut self) {
        if self.side.shown.search().is_some() {
            self.show_side(Side::Members);
        } else {
            self.search_closed();
        }
        self.side.search.closes += 1;
    }

    /// Les résultats ne sont plus montrés (fermés, remplacés par les
    /// épinglés, autre serveur) : la barre se vide et reprend « Ce
    /// canal ». Une page encore en route sera ignorée.
    pub(super) fn search_closed(&mut self) {
        self.side.search.requests.drop_queued();
        self.side.search.bar.write("", &mut self.revisions);
        self.side.search.scope = SearchScopeChoice::default();
    }

    /// The bar follows the shown server: text typed in one server, not
    /// yet searched, is not left in the bar of another (F220). A detour
    /// through a screen without a server (home) keeps it, like the
    /// results.
    pub(super) fn search_bar_follows(&mut self, shown: Option<ServerId>) {
        let memory = &mut self.side.search;
        if shown.is_none() || memory.bar_server == shown {
            return;
        }
        memory.bar_server = shown;
        if !memory.bar.text().is_empty() {
            memory.bar.write("", &mut self.revisions);
        }
    }

    /// Recherche envoyée et ouverte.
    pub(super) fn running(&self) -> Option<&Running> {
        self.side.shown.search()?.lookup.sent()
    }

    /// Recherche envoyée et ouverte sur ce serveur, à modifier.
    pub(super) fn running_on(&mut self, server: ServerId) -> Option<&mut Running> {
        let panel = self.side.shown.search_mut()?;
        if panel.server != server {
            return None;
        }
        panel.lookup.sent_mut()
    }

    /// Un saut vers ce message a été refusé : il n'est plus lisible, son
    /// résultat est retiré (F224).
    pub(super) fn search_result_gone(&mut self, server: ServerId, message: MessageId) {
        if let Some(running) = self.running_on(server) {
            running.list.removed(message);
        }
    }

    /// Tire les extraits des résultats ouverts, avant chaque écran publié
    /// (F193, F222).
    pub(super) fn sync_search_excerpts(&mut self, states: &dyn ServerStates) {
        let Some(server) = self.side.shown.search().map(SearchPanel::server) else {
            return;
        };
        let Some(state) = states.state(server) else {
            return;
        };
        if let Some(running) = self.running_on(server) {
            running
                .excerpts
                .sync(&running.words, running.list.messages(), state);
        }
    }
}

/// Canaux du serveur et leur réglage d'historique.
fn layout(state: &ServerState) -> Vec<(ChannelId, HistoryMode)> {
    state
        .channels()
        .iter()
        .map(|channel| (channel.id, channel.history))
        .collect()
}
