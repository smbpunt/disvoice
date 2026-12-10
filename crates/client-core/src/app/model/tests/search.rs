//! Recherche (F220 à F222) : barre de l'en-tête, portée, colonne des
//! résultats, pages demandées une à une, refus et fermeture.

use disvoice_protocol::{
    ChatMessage, ClientMessage, ErrorCode, MAX_SEARCH_CHARS, MessageBody, Role, SearchScope,
    ServerMessage,
};

use super::pins::{DONE, MORE, SERVER, opened, toggle};
use super::{ANNONCES, BOB, DISCUSSION, Harness, channel, message};
use crate::app::command::{Command, Purpose};
use crate::app::intent::{Field, Intent, SearchIntent, SearchScopeChoice};
use crate::app::view::{SearchBody, SearchItemView, SearchMore, SearchView, SideView};
use crate::servers::RequestError;

/// Message `id` de bob dans `channel_id`, au texte `body`.
pub(super) fn written(id: u64, channel_id: u64, body: &str) -> ChatMessage {
    ChatMessage {
        body: MessageBody::new(body).unwrap(),
        ..message(id, channel_id, BOB)
    }
}

/// Page `search_results` des messages `ids` d'« annonces », « été {id} ».
pub(super) fn results(ids: &[u64], state: disvoice_protocol::HistoryState) -> ServerMessage {
    ServerMessage::SearchResults {
        messages: ids
            .iter()
            .map(|id| written(*id, ANNONCES, &format!("Un été {id}")))
            .collect(),
        state,
    }
}

/// Tape `text` dans la barre puis Entrée.
pub(super) fn search(harness: &mut Harness, text: &str) -> Vec<Command> {
    harness.intent(Intent::Edit(Field::Search, text.to_owned()));
    harness.intent(Intent::Submit(Field::Search))
}

/// Recherche envoyée parmi les effets : portée, texte, curseur et numéro.
pub(super) fn search_request(
    commands: &[Command],
) -> Option<(SearchScope, String, Option<u64>, u64)> {
    commands.iter().find_map(|command| match command {
        Command::Request {
            message:
                ClientMessage::SearchMessages {
                    scope,
                    query,
                    before,
                },
            purpose: Purpose::Search(ticket),
            ..
        } => Some((
            *scope,
            query.as_str().to_owned(),
            before.map(|id| id.get()),
            *ticket,
        )),
        _ => None,
    })
}

/// Résultats ouverts dans la colonne de droite.
pub(super) fn shown(harness: &Harness) -> SearchView {
    match harness.server_view().side {
        SideView::Search(search) => search,
        other => panic!("résultats attendus, reçu {other:?}"),
    }
}

pub(super) fn items(harness: &Harness) -> Vec<SearchItemView> {
    match shown(harness).body {
        SearchBody::Items(items) => items,
        other => panic!("résultats attendus, reçu {other:?}"),
    }
}

/// Résultats affichés, par le saut de chacun.
pub(super) fn found(harness: &Harness) -> Vec<u64> {
    items(harness)
        .iter()
        .map(|item| match item.jump {
            Intent::JumpToMessage(_, id) => id.get(),
            ref other => panic!("saut attendu, reçu {other:?}"),
        })
        .collect()
}

pub(super) fn refuse_search(harness: &mut Harness, ticket: u64, error: RequestError) {
    let commands = harness.model.request_answered(
        SERVER,
        Purpose::Search(ticket),
        Err(error),
        &harness.states,
    );
    harness.apply_local(&commands);
}

fn this_channel(id: u64) -> SearchScope {
    SearchScope::Channel {
        channel_id: channel(id),
    }
}

/// F220, F221 : une recherche vide ou faite de mots d'un seul caractère
/// n'est pas envoyée ; vide, rien ne s'ouvre ; d'un seul caractère, la
/// colonne le dit.
#[test]
fn an_empty_or_one_letter_search_is_not_sent() {
    let mut harness = opened(Role::Member);
    for text in ["", "   "] {
        assert!(search(&mut harness, text).is_empty(), "{text:?}");
        assert_eq!(harness.server_view().side, SideView::Members);
    }
    for text in ["a", "a b é"] {
        let commands = search(&mut harness, text);
        assert_eq!(search_request(&commands), None, "{text:?}");
        assert_eq!(shown(&harness).body, SearchBody::TooShort);
        assert_eq!(shown(&harness).more, SearchMore::Complete);
    }
    // Un mot de deux caractères suffit, même avec d'autres d'un seul.
    let commands = search(&mut harness, "a été");
    assert_eq!(
        search_request(&commands).map(|(_, text, ..)| text),
        Some("a été".to_owned())
    );
    assert_eq!(shown(&harness).body, SearchBody::Searching);
}

/// F221 : la barre prend 100 caractères au plus, la borne du protocole ;
/// un collage plus long est coupé. `Field::empty_text` est le contenu que
/// l'interface crée pour le champ (`TextInput::new`).
#[test]
fn the_search_bar_takes_a_hundred_characters_at_most() {
    assert_eq!(Field::Search.max_chars(), Some(MAX_SEARCH_CHARS));
    assert_eq!(MAX_SEARCH_CHARS, 100);
    let mut bar = Field::Search.empty_text();
    bar.replace(None, &"é".repeat(150));
    assert_eq!(bar.text().chars().count(), 100);
}

/// F220 : « Ce canal » par défaut, le canal affiché ; « Tout le serveur »
/// sur choix, pour la recherche suivante.
#[test]
fn this_channel_is_the_default_scope() {
    let mut harness = opened(Role::Member);
    let bar = super::pins::chat(&harness).search;
    assert_eq!(
        bar.scopes
            .iter()
            .map(|s| s.label.as_str())
            .collect::<Vec<_>>(),
        ["Ce canal", "Tout le serveur"]
    );
    assert!(bar.scopes[0].selected && !bar.scopes[1].selected);
    let commands = search(&mut harness, "été");
    assert_eq!(
        search_request(&commands).map(|(scope, ..)| scope),
        Some(this_channel(ANNONCES))
    );
    harness.message(SERVER, results(&[160], DONE));
    harness.intent(Intent::Search(SearchIntent::Scope(
        SearchScopeChoice::Server,
    )));
    assert!(super::pins::chat(&harness).search.scopes[1].selected);
    let commands = harness.intent(Intent::Submit(Field::Search));
    assert_eq!(
        search_request(&commands).map(|(scope, ..)| scope),
        Some(SearchScope::Server)
    );
}

/// F222 : 25 par page, « Voir plus de résultats » demande ceux d'avant le
/// dernier reçu, sans doublon ; « Aucun résultat. » sans résultat.
#[test]
fn results_are_paged_from_the_last_one_received() {
    let mut harness = opened(Role::Member);
    let commands = search(&mut harness, "été");
    assert_eq!(
        search_request(&commands).map(|(.., before, _)| before),
        Some(None)
    );
    harness.message(SERVER, results(&[160, 120, 90], MORE));
    assert_eq!(found(&harness), [160, 120, 90]);
    let more = shown(&harness).more;
    assert_eq!(more, SearchMore::More(Intent::Search(SearchIntent::More)));
    let commands = harness.intent(Intent::Search(SearchIntent::More));
    assert_eq!(
        search_request(&commands).map(|(.., before, _)| before),
        Some(Some(90))
    );
    assert_eq!(shown(&harness).more, SearchMore::Loading);
    // Une seule page à la fois.
    assert!(
        harness
            .intent(Intent::Search(SearchIntent::More))
            .is_empty()
    );
    harness.message(SERVER, results(&[90, 40], DONE));
    assert_eq!(found(&harness), [160, 120, 90, 40]);
    assert_eq!(shown(&harness).more, SearchMore::Complete);
    let first = &items(&harness)[0];
    assert_eq!(
        (first.author.as_str(), first.channel.as_str()),
        ("bob", "annonces")
    );
    assert_eq!(first.time, "27/11/2026 13:05");
    search(&mut harness, "hiver");
    harness.message(SERVER, results(&[], DONE));
    assert_eq!(shown(&harness).body, SearchBody::Empty);
}

/// Une nouvelle recherche rend caduque celle en route : elle attend son
/// tour, et la page en retard n'est pas montrée.
#[test]
fn a_new_search_makes_the_late_page_stale() {
    let mut harness = opened(Role::Member);
    assert!(search_request(&search(&mut harness, "été")).is_some());
    // Rien ne part tant que la première n'a pas sa page.
    assert_eq!(search_request(&search(&mut harness, "hiver")), None);
    assert_eq!(shown(&harness).body, SearchBody::Searching);
    let commands = harness.message(SERVER, results(&[160], DONE));
    assert_eq!(
        search_request(&commands).map(|(_, text, ..)| text),
        Some("hiver".to_owned())
    );
    assert_eq!(shown(&harness).body, SearchBody::Searching);
    harness.message(SERVER, results(&[120], DONE));
    assert_eq!(found(&harness), [120]);
}

/// Un refus : texte du catalogue et « Réessayer », jamais « Recherche… »
/// sans fin ; la redemande repart de la page refusée.
#[test]
fn a_refusal_can_be_retried() {
    let mut harness = opened(Role::Member);
    let (.., ticket) = search_request(&search(&mut harness, "été")).unwrap();
    refuse_search(
        &mut harness,
        ticket,
        RequestError::Rejected(ErrorCode::NotFound),
    );
    let SearchBody::Failed(failure) = shown(&harness).body else {
        panic!("échec attendu");
    };
    assert!(failure.text.starts_with("Recherche impossible : "));
    assert_eq!(failure.retry, Intent::Search(SearchIntent::Retry));
    // Un refus d'une demande inconnue ne change rien.
    refuse_search(&mut harness, ticket + 7, RequestError::Interrupted);
    let commands = harness.intent(failure.retry);
    let (.., before, again) = search_request(&commands).unwrap();
    assert_eq!(before, None);
    assert_ne!(again, ticket);
    harness.message(SERVER, results(&[160, 120], MORE));
    let (.., ticket) = search_request(&harness.intent(Intent::Search(SearchIntent::More))).unwrap();
    refuse_search(
        &mut harness,
        ticket,
        RequestError::Rejected(ErrorCode::Forbidden),
    );
    assert_eq!(found(&harness), [160, 120]);
    let SearchMore::Failed(failure) = shown(&harness).more else {
        panic!("échec de la page suivante attendu");
    };
    let commands = harness.intent(failure.retry);
    assert_eq!(
        search_request(&commands).map(|(.., before, _)| before),
        Some(Some(120))
    );
}

/// F222 : les résultats restent au changement de canal ; « Ce canal » vaut
/// alors le canal affiché. Un autre serveur rend la colonne aux membres.
#[test]
fn results_stay_when_the_channel_changes() {
    let mut harness = opened(Role::Member);
    search(&mut harness, "été");
    harness.message(SERVER, results(&[160], DONE));
    harness.intent(Intent::SelectChannel(channel(DISCUSSION)));
    assert_eq!(found(&harness), [160]);
    let commands = harness.intent(Intent::Submit(Field::Search));
    assert_eq!(
        search_request(&commands).map(|(scope, ..)| scope),
        Some(this_channel(DISCUSSION))
    );
    harness.message(SERVER, results(&[150], DONE));
    harness.intent(Intent::Search(SearchIntent::Scope(
        SearchScopeChoice::Server,
    )));
    harness.connect(2, "Deux", Role::Member);
    harness.intent(Intent::SelectServer(crate::servers::ServerId(2)));
    assert_eq!(harness.server_view().side, SideView::Members);
    // La barre de l'autre serveur ne garde ni le texte ni la portée.
    let bar = super::pins::chat(&harness).search;
    assert_eq!(bar.query.text, "");
    assert!(bar.scopes[0].selected);
}

/// F222 : fermer la recherche rend la colonne aux membres, qu'elle ait
/// remplacé les épinglés ou non ; la barre se vide, « Ce canal » revient
/// et la zone d'écriture reprend le focus. Rouvrir les épinglés remplace
/// les résultats.
#[test]
fn closing_gives_the_column_back_to_the_members() {
    let mut harness = opened(Role::Member);
    toggle(&mut harness);
    harness.intent(Intent::Search(SearchIntent::Scope(
        SearchScopeChoice::Server,
    )));
    search(&mut harness, "été");
    assert!(!super::pins::chat(&harness).pins_open);
    let before = harness.view();
    harness.intent(Intent::Search(SearchIntent::Close));
    let after = harness.view();
    assert_eq!(harness.server_view().side, SideView::Members);
    assert_eq!(after.focus, Some(Field::Composer));
    assert_ne!(after.focus_revision, before.focus_revision);
    let bar = super::pins::chat(&harness).search;
    assert_eq!(bar.query.text, "");
    assert!(bar.query.revision > before.field(Field::Search).unwrap().revision);
    assert!(bar.scopes[0].selected);
    // La page en retard de la recherche fermée est ignorée.
    harness.message(SERVER, results(&[160], DONE));
    assert_eq!(harness.server_view().side, SideView::Members);
    // Ouverts par-dessus les épinglés, fermés : les membres, pas les
    // épinglés ; les épinglés rouverts remplacent les résultats.
    toggle(&mut harness);
    harness.intent(Intent::Search(SearchIntent::Scope(
        SearchScopeChoice::Server,
    )));
    search(&mut harness, "été");
    toggle(&mut harness);
    assert!(matches!(harness.server_view().side, SideView::Pins(_)));
    let bar = super::pins::chat(&harness).search;
    assert_eq!(bar.query.text, "");
    assert!(bar.scopes[0].selected);
    toggle(&mut harness);
    assert_eq!(harness.server_view().side, SideView::Members);
}
