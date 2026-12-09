//! Recherche sur le stockage, à exécuter d'un bloc dans le thread de la
//! base : ce que le demandeur peut chercher vient de `rights` et est
//! appliqué par le stockage avant la limite de la page ; chaque résultat
//! est revérifié par la règle pure (`Query::matches`).

use disvoice_protocol::{
    ChannelId, ChatMessage, HistoryState, MAX_PAGE_BYTES, MessageId, SEARCH_PAGE_SIZE, SearchQuery,
    SearchScope,
};
use disvoice_text::Query;

use crate::chat::page::{Keep, fit, message_bytes, search_envelope_bytes};
use crate::chat::rules::page;
use crate::chat::store::ChatError;
use crate::rights::{self, ChannelPolicy, Searchable, Viewer};
use crate::server_info::{Layout, LayoutStore};
use crate::storage::StoreError;

/// Lecture de l'index de recherche.
pub(crate) trait SearchReader {
    /// Au plus `limit` messages qui correspondent à `query` (F221), que
    /// `within` admet, antérieurs à `before` (tous si `None`), du plus
    /// récent au plus ancien. Le filtre `within` est appliqué avant la
    /// limite : une page n'est jamais creusée par les droits.
    fn search_messages(
        &self,
        query: &Query,
        within: &Searchable,
        before: Option<MessageId>,
        limit: usize,
    ) -> Result<Vec<ChatMessage>, StoreError>;
}

/// Page de résultats prête à envoyer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SearchPage {
    /// Résultats, du plus récent au plus ancien.
    pub(crate) messages: Vec<ChatMessage>,
    /// Reste-t-il des résultats plus anciens ?
    pub(crate) state: HistoryState,
}

impl SearchPage {
    /// Page vide, rien de plus.
    fn empty() -> Self {
        Self {
            messages: Vec::new(),
            state: HistoryState::Complete,
        }
    }
}

/// Résultats de `query` dans `scope` antérieurs à `before`, vus par
/// `viewer` (F221 à F223) : au plus 25, bornés en octets, chacun avec la
/// variante du message cité choisie pour lui (F213). Les droits sont relus
/// à chaque page. Une recherche sans mot utilisable rend une page vide.
pub(crate) fn search<S>(
    store: &S,
    viewer: Viewer,
    scope: SearchScope,
    query: &SearchQuery,
    before: Option<MessageId>,
) -> Result<SearchPage, ChatError>
where
    S: LayoutStore + SearchReader,
{
    let layout = store.layout()?;
    let within = searchable(viewer, &layout, scope)?;
    let query = Query::new(query.as_str());
    if query.is_empty() || within.is_empty() {
        return Ok(SearchPage::empty());
    }
    let (rows, state) = checked_page(store, &query, &within, before)?;
    let messages = rows
        .into_iter()
        .filter_map(|message| {
            let policy = policy_of(&layout, message.channel_id)?;
            Some(rights::message_for(viewer, policy, message))
        })
        .collect();
    Ok(bounded(messages, state))
}

/// Au plus 25 lignes lues dans l'index, revérifiées par la règle pure et
/// par les droits. L'état vient de l'index : `more` dès qu'il a rendu une
/// 26ᵉ ligne, même si la revérification en écarte. Une ligne écartée ne
/// fait rien sauter : la page suivante (`before` = dernier résultat
/// rendu) la relit et l'écarte de nouveau. Si toutes les lignes lues sont
/// écartées et qu'il en reste, la lecture continue après la dernière lue,
/// pour ne jamais rendre une page vide marquée `more`.
fn checked_page<S: SearchReader>(
    store: &S,
    query: &Query,
    within: &Searchable,
    mut before: Option<MessageId>,
) -> Result<(Vec<ChatMessage>, HistoryState), StoreError> {
    loop {
        let rows = store.search_messages(query, within, before, SEARCH_PAGE_SIZE + 1)?;
        let (read, state) = page(rows, SEARCH_PAGE_SIZE);
        let last_read = read.last().map(|message| message.id);
        let total = read.len();
        let kept: Vec<ChatMessage> = read
            .into_iter()
            .filter(|message| query.matches(message.body.as_str()))
            .filter(|message| within.admits(message.channel_id, message.id))
            .collect();
        if kept.len() < total {
            tracing::warn!(
                "recherche : {} lignes de l'index écartées",
                total - kept.len()
            );
        }
        if !kept.is_empty() || state == HistoryState::Complete {
            return Ok((kept, state));
        }
        before = last_read;
    }
}

/// Ce que `viewer` peut chercher dans `scope`. Un canal visé inconnu est
/// introuvable ; ses droits sont ceux de l'historique.
fn searchable(
    viewer: Viewer,
    layout: &Layout,
    scope: SearchScope,
) -> Result<Searchable, ChatError> {
    match scope {
        SearchScope::Channel { channel_id } => {
            let policy = policy_of(layout, channel_id).ok_or(ChatError::NotFound)?;
            Ok(rights::search_in_channel(viewer, channel_id, policy)?)
        }
        SearchScope::Server => Ok(rights::search_on_server(viewer, &layout.channels)),
    }
}

/// Politique d'un canal de la disposition ; `None` s'il n'existe pas.
fn policy_of(layout: &Layout, channel_id: ChannelId) -> Option<ChannelPolicy> {
    layout
        .channels
        .iter()
        .find(|channel| channel.id == channel_id)
        .map(ChannelPolicy::of)
}

/// Coupe la page (du plus récent au plus ancien) pour que la trame tienne
/// dans `MAX_PAGE_BYTES`, en gardant les plus récents.
fn bounded(mut messages: Vec<ChatMessage>, state: HistoryState) -> SearchPage {
    let sizes: Vec<usize> = messages.iter().map(message_bytes).collect();
    let budget = MAX_PAGE_BYTES.saturating_sub(search_envelope_bytes());
    let kept = fit(&sizes, budget, Keep::First);
    let state = if kept.end < messages.len() {
        HistoryState::More
    } else {
        state
    };
    messages.truncate(kept.end);
    SearchPage { messages, state }
}

#[cfg(test)]
mod tests;
