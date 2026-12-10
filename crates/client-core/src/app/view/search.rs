//! Recherche à l'écran (F220 à F224) : barre de l'en-tête du chat et
//! résultats de la colonne de droite, tels que le modèle les tient. Les
//! extraits viennent de `crates/text` ; rien n'est filtré ici.

use disvoice_protocol::ChatMessage;

use super::super::intent::{Intent, SearchIntent, SearchScopeChoice};
use super::super::model::AppModel;
use super::super::model::search::{Fetch, Lookup, Running, SearchPanel};
use super::channels::kind;
use super::excerpt::{ExcerptPart, parts};
use super::{ChannelKindView, FieldView, field_view};
use crate::i18n::{ConnectionText, SearchLabel, SearchText};
use crate::servers::RequestError;
use crate::state::ServerState;

/// Barre de recherche de l'en-tête du chat (F220).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchBarView {
    /// Texte saisi.
    pub query: FieldView,
    /// Invite de la barre vide.
    pub placeholder: String,
    /// « Ce canal » et « Tout le serveur », dans cet ordre.
    pub scopes: Vec<SearchScopeView>,
}

/// Choix de portée de la barre.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchScopeView {
    /// « Ce canal » ou « Tout le serveur ».
    pub label: String,
    /// Choix en cours.
    pub selected: bool,
    /// Action d'un clic.
    pub intent: Intent,
}

/// Résultats de la colonne de droite (F222).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchView {
    /// Contenu.
    pub body: SearchBody,
    /// Bas de la liste.
    pub more: SearchMore,
    /// Ferme la recherche, la colonne revient aux membres.
    pub close: Intent,
}

/// Contenu des résultats.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SearchBody {
    /// « Tapez au moins deux caractères. » : rien n'a été envoyé (F221).
    TooShort,
    /// Première page attendue.
    Searching,
    /// Première page refusée ou perdue.
    Failed(SearchFailureView),
    /// « Aucun résultat. » (F222).
    Empty,
    /// Résultats, du plus récent au plus ancien.
    Items(Vec<SearchItemView>),
}

/// Bas de la liste des résultats.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SearchMore {
    /// Plus rien à charger.
    Complete,
    /// « Voir plus de résultats ».
    More(Intent),
    /// Page suivante attendue.
    Loading,
    /// Page suivante refusée ou perdue.
    Failed(SearchFailureView),
}

/// Échec d'une page, avec sa raison et de quoi réessayer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchFailureView {
    /// « Recherche impossible : {raison} ».
    pub text: String,
    /// « Réessayer ».
    pub retry: Intent,
}

/// Un résultat (F222).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchItemView {
    /// Pseudo de l'auteur.
    pub author: String,
    /// Date et heure d'envoi.
    pub time: String,
    /// Nom du canal du message.
    pub channel: String,
    /// Texte ou vocal, pour le signe devant le nom.
    pub channel_kind: ChannelKindView,
    /// Extrait, mots trouvés en évidence, spoilers masqués (F193, F222).
    pub excerpt: Vec<ExcerptPart>,
    /// Action d'un clic : saut au message, en ouvrant son canal (F214).
    pub jump: Intent,
}

/// Barre de recherche, dans l'en-tête du chat affiché.
pub(super) fn bar(model: &AppModel) -> SearchBarView {
    let lang = model.lang();
    let memory = &model.side.search;
    SearchBarView {
        query: field_view(&memory.bar),
        placeholder: SearchLabel::Placeholder.text(lang).to_owned(),
        scopes: SearchScopeChoice::ALL
            .into_iter()
            .map(|choice| SearchScopeView {
                label: match choice {
                    SearchScopeChoice::Channel => SearchLabel::ThisChannel,
                    SearchScopeChoice::Server => SearchLabel::WholeServer,
                }
                .text(lang)
                .to_owned(),
                selected: memory.scope == choice,
                intent: Intent::Search(SearchIntent::Scope(choice)),
            })
            .collect(),
    }
}

/// Résultats ouverts sur le serveur affiché.
pub(super) fn list(model: &AppModel, panel: &SearchPanel, state: &ServerState) -> SearchView {
    let (body, more) = match &panel.lookup {
        Lookup::TooShort => (SearchBody::TooShort, SearchMore::Complete),
        Lookup::Sent(running) => (body(model, running, state), more(model, running)),
    };
    SearchView {
        body,
        more,
        close: Intent::Search(SearchIntent::Close),
    }
}

/// Contenu : attente, échec ou aucun résultat tant que rien n'est
/// arrivé, sinon les résultats.
fn body(model: &AppModel, running: &Running, state: &ServerState) -> SearchBody {
    let list = &running.list;
    if !list.loaded() {
        return match &running.fetch {
            Fetch::Waiting => SearchBody::Searching,
            Fetch::Failed(error) => SearchBody::Failed(failure(model, error)),
            Fetch::Settled => SearchBody::Empty,
        };
    }
    let items: Vec<_> = list
        .messages()
        .map(|message| item(model, running, state, message))
        .collect();
    if items.is_empty() && list.next_page().is_none() {
        SearchBody::Empty
    } else {
        SearchBody::Items(items)
    }
}

/// Bas de la liste, une fois la première page arrivée.
fn more(model: &AppModel, running: &Running) -> SearchMore {
    if !running.list.loaded() {
        return SearchMore::Complete;
    }
    match &running.fetch {
        Fetch::Waiting => SearchMore::Loading,
        Fetch::Failed(error) => SearchMore::Failed(failure(model, error)),
        Fetch::Settled => match running.list.next_page() {
            Some(_) => SearchMore::More(Intent::Search(SearchIntent::More)),
            None => SearchMore::Complete,
        },
    }
}

fn failure(model: &AppModel, error: &RequestError) -> SearchFailureView {
    let lang = model.lang();
    let reason = ConnectionText::Request(error.clone(), model.zone).text(lang);
    SearchFailureView {
        text: SearchText::Failed(reason).text(lang),
        retry: Intent::Search(SearchIntent::Retry),
    }
}

fn item(
    model: &AppModel,
    running: &Running,
    state: &ServerState,
    message: &ChatMessage,
) -> SearchItemView {
    let channel = state.channel(message.channel_id);
    SearchItemView {
        author: message.author_nickname.to_string(),
        time: model.zone.format_in(message.created_at, model.lang()),
        channel: channel
            .map(|info| info.name.to_string())
            .unwrap_or_default(),
        channel_kind: channel.map_or(ChannelKindView::Text, |info| kind(&info.kind)),
        excerpt: running
            .excerpts
            .get(message.id)
            .map(parts)
            .unwrap_or_default(),
        jump: Intent::JumpToMessage(message.channel_id, message.id),
    }
}
