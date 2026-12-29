//! Search on screen (F220 to F224): the bar of the top row, and the results
//! of the right column with the choice of scope, as the model holds them.
//! Excerpts come from `crates/text`; nothing is filtered here.

use disvoice_protocol::ChatMessage;

use super::super::intent::{CardTarget, Intent, SearchIntent, SearchScopeChoice};
use super::super::model::AppModel;
use super::super::model::playback::Place;
use super::super::model::search::{Fetch, Lookup, Running, SearchPanel};
use super::channels::kind;
use super::excerpt::{ExcerptPart, parts, result_parts, shown_of};
use super::note::{SeeVideoView, see_video};
use super::{ChannelKindView, FieldView, field_view};
use crate::i18n::{ConnectionText, SearchLabel, SearchText};
use crate::servers::{RequestError, ServerId};
use crate::state::ServerState;

/// Search bar of the top row, while a server is open (F220).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchBarView {
    /// Texte saisi.
    pub query: FieldView,
    /// Placeholder of the empty bar: "Search in {server}".
    pub placeholder: String,
}

/// Choice of scope, at the top of the results.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchScopeView {
    /// "This channel" or "Whole server".
    pub label: String,
    /// Choix en cours.
    pub selected: bool,
    /// Action of a click: relaunches the shown search with this scope.
    pub intent: Intent,
}

/// Right column results (F222).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchView {
    /// "This channel" and "Whole server", in this order, at the top of
    /// the results (F220).
    pub scopes: Vec<SearchScopeView>,
    /// Contenu.
    pub body: SearchBody,
    /// Bottom of the list.
    pub more: SearchMore,
    /// Closes the search, the column goes back to the members.
    pub close: Intent,
}

/// Content of the results.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SearchBody {
    /// "Type at least two characters.": nothing was sent (F221).
    TooShort,
    /// First page awaited.
    Searching,
    /// First page refused or lost.
    Failed(SearchFailureView),
    /// "No results." (F222).
    Empty,
    /// Results, from most recent to oldest.
    Items(Vec<SearchItemView>),
}

/// Bottom of the results list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SearchMore {
    /// Nothing more to load.
    Complete,
    /// "See more results".
    More(Intent),
    /// Page suivante attendue.
    Loading,
    /// Next page refused or lost.
    Failed(SearchFailureView),
}

/// Failure of a page, with its reason and a way to retry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchFailureView {
    /// « Recherche impossible : {raison} ».
    pub text: String,
    /// "Retry".
    pub retry: Intent,
}

/// A result (F222).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchItemView {
    /// Nickname of the author.
    pub author: String,
    /// Card of the author, opened by their nickname (F308).
    pub author_card: CardTarget,
    /// Date and time sent.
    pub time: String,
    /// Channel name of the message.
    pub channel: String,
    /// Text or voice, for the sign before the name.
    pub channel_kind: ChannelKindView,
    /// Excerpt, found words highlighted, spoilers hidden (F193, F222),
    /// followed by the name of a file found by its name (F245).
    pub excerpt: Vec<ExcerptPart>,
    /// Click action: jump to the message, opening its channel (F214).
    pub jump: Intent,
    /// The message is the note of a video that plays (F539).
    pub video: Option<SeeVideoView>,
}

/// Search bar of the open server, named `server`.
pub(super) fn bar(model: &AppModel, server: &str) -> SearchBarView {
    SearchBarView {
        query: field_view(&model.side.search.bar),
        placeholder: SearchText::Placeholder(server.to_owned()).text(model.lang()),
    }
}

/// What the results depend on besides the model: their server, and the active
/// voice all servers combined.
type Around<'a> = (&'a ServerState, Option<Place>);

/// Results open on the shown server, the scope at the top.
pub(super) fn list(model: &AppModel, panel: &SearchPanel, around: Around<'_>) -> SearchView {
    let lang = model.lang();
    let (body, more) = match &panel.lookup {
        Lookup::TooShort => (SearchBody::TooShort, SearchMore::Complete),
        Lookup::Sent(running) => (
            body(model, panel.server(), running, around),
            more(model, running),
        ),
    };
    SearchView {
        scopes: SearchScopeChoice::ALL
            .into_iter()
            .map(|choice| SearchScopeView {
                label: match choice {
                    SearchScopeChoice::Channel => SearchLabel::ThisChannel,
                    SearchScopeChoice::Server => SearchLabel::WholeServer,
                }
                .text(lang)
                .to_owned(),
                selected: model.side.search.scope == choice,
                intent: Intent::Search(SearchIntent::Scope(choice)),
            })
            .collect(),
        body,
        more,
        close: Intent::Search(SearchIntent::Close),
    }
}

/// Content: waiting, failure or no result as long as nothing has
/// arrived, otherwise the results.
fn body(model: &AppModel, server: ServerId, running: &Running, around: Around<'_>) -> SearchBody {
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
        .map(|message| item(model, server, running, around, message))
        .collect();
    if items.is_empty() && list.next_page().is_none() {
        SearchBody::Empty
    } else {
        SearchBody::Items(items)
    }
}

/// Bottom of the list, once the first page has arrived.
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
    server: ServerId,
    running: &Running,
    (state, voice): Around<'_>,
    message: &ChatMessage,
) -> SearchItemView {
    let channel = state.channel(message.channel_id);
    SearchItemView {
        // Its author renamed since the search: the current nickname (F280).
        author: state.author_nickname(message).to_string(),
        author_card: CardTarget::new(server, message.author_id),
        time: model.zone.format_in(message.created_at, model.lang()),
        channel: channel
            .map(|info| info.name.to_string())
            .unwrap_or_default(),
        channel_kind: channel.map_or(ChannelKindView::Text, |info| kind(&info.kind)),
        excerpt: result_parts(
            running
                .excerpts
                .get(message.id)
                .map(|excerpt| parts(excerpt, &shown_of(state, message)))
                .unwrap_or_default(),
            message,
            &running.words,
            model.lang(),
        ),
        jump: Intent::JumpToMessage(message.channel_id, message.id),
        video: see_video((server, state), message.id, voice, model.lang()),
    }
}
