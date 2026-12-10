//! Résultats d'une recherche et demandes en route (F222, F224), sans
//! réseau.

use disvoice_protocol::{
    ChannelId, ChatMessage, HistoryState, MentionSet, MessageBody, MessageId, Nickname, PinState,
    Timestamp, UserId,
};
use disvoice_text::Query;

use super::{SearchList, SearchRequest, SearchRequests};
use crate::servers::ServerId;

const MORE: HistoryState = HistoryState::More;
const DONE: HistoryState = HistoryState::Complete;

fn id(id: u64) -> MessageId {
    MessageId::new(id).expect("message")
}

fn message(number: u64, body: &str) -> ChatMessage {
    ChatMessage {
        id: id(number),
        channel_id: ChannelId::new(1).expect("canal"),
        author_id: UserId::new(2).expect("auteur"),
        author_nickname: Nickname::new("bob").expect("pseudo"),
        body: MessageBody::new(body).expect("texte"),
        created_at: Timestamp(1_795_784_709_000),
        edited_at: None,
        mentions: MentionSet::none(),
        pin: PinState::Unpinned,
        reply: None,
    }
}

/// Résultats `ids`, du plus récent au plus ancien comme dans
/// `search_results`.
fn found(ids: &[u64]) -> Vec<ChatMessage> {
    ids.iter()
        .map(|number| message(*number, &format!("été {number}")))
        .collect()
}

fn listed(list: &SearchList) -> Vec<u64> {
    list.messages().map(|message| message.id.get()).collect()
}

fn request(server: u32, search: u64, ticket: u64) -> SearchRequest {
    SearchRequest {
        server: ServerId(server),
        search,
        ticket,
        cursor: None,
    }
}

/// F222 : la première page remplit la liste ; la suivante part du plus
/// ancien résultat reçu et n'ajoute que des résultats plus anciens, sans
/// doublon.
#[test]
fn pages_follow_the_oldest_result_without_duplicates() {
    let mut list = SearchList::default();
    assert!(!list.loaded());
    assert_eq!(list.next_page(), None);
    list.page(None, &found(&[90, 70, 50]), MORE);
    assert_eq!(listed(&list), [90, 70, 50]);
    assert_eq!(list.next_page(), Some(id(50)));
    // Une page qui reprendrait un résultat déjà là n'en fait pas un double.
    list.page(Some(id(50)), &found(&[50, 40, 30]), DONE);
    assert_eq!(listed(&list), [90, 70, 50, 40, 30]);
    assert_eq!(list.next_page(), None);
}

/// La borne de la page suivante reste le plus ancien résultat reçu, même
/// s'il a été retiré depuis.
#[test]
fn the_cursor_survives_a_removed_result() {
    let mut list = SearchList::default();
    list.page(None, &found(&[90, 50]), MORE);
    list.removed(id(50));
    assert_eq!(listed(&list), [90]);
    assert_eq!(list.next_page(), Some(id(50)));
    list.removed(id(90));
    assert_eq!(list.next_page(), Some(id(50)));
}

/// Une première page vide, complète : aucun résultat, rien à charger.
#[test]
fn an_empty_first_page_is_complete() {
    let mut list = SearchList::default();
    list.page(None, &[], DONE);
    assert!(list.loaded());
    assert_eq!(listed(&list), Vec::<u64>::new());
    assert_eq!(list.next_page(), None);
}

/// Une page suivante sans première page n'est pas montrée ; une nouvelle
/// première page remplace tout.
#[test]
fn a_first_page_replaces_everything() {
    let mut list = SearchList::default();
    list.page(Some(id(50)), &found(&[40]), DONE);
    assert!(!list.loaded());
    list.page(None, &found(&[90, 80]), MORE);
    list.page(None, &found(&[60]), DONE);
    assert_eq!(listed(&list), [60]);
    assert_eq!(list.next_page(), None);
}

/// F224 : un résultat modifié qui correspond encore montre son nouveau
/// texte, sinon il sort ; un message qui n'est pas un résultat n'entre
/// pas.
#[test]
fn an_edited_result_stays_only_if_it_still_matches() {
    let query = Query::new("ete");
    let mut list = SearchList::default();
    list.page(None, &found(&[90, 70]), DONE);
    list.edited(&message(90, "Un ÉTÉ chaud"), &query);
    let body = list.messages().next().map(|m| m.body.as_str().to_owned());
    assert_eq!(body.as_deref(), Some("Un ÉTÉ chaud"));
    list.edited(&message(70, "hiver"), &query);
    assert_eq!(listed(&list), [90]);
    list.edited(&message(10, "été"), &query);
    assert_eq!(listed(&list), [90]);
}

/// Une seule demande en route : la suivante attend, une plus récente la
/// remplace, et part quand la première a sa page.
#[test]
fn one_request_at_a_time() {
    let mut requests = SearchRequests::default();
    assert_eq!(requests.submit(request(1, 1, 1)), Some(request(1, 1, 1)));
    assert_eq!(requests.submit(request(1, 2, 2)), None);
    assert_eq!(requests.submit(request(1, 3, 3)), None);
    assert_eq!(requests.next(), None);
    // La page en retard est rattachée à la première demande.
    assert_eq!(requests.answered(ServerId(1)), Some(request(1, 1, 1)));
    assert_eq!(requests.next(), Some(request(1, 3, 3)));
    assert_eq!(requests.answered(ServerId(2)), None);
    assert_eq!(requests.answered(ServerId(1)), Some(request(1, 3, 3)));
    assert_eq!(requests.answered(ServerId(1)), None);
}

/// Un refus termine sa demande, et seulement elle ; une coupure oublie les
/// demandes de sa connexion ; une recherche fermée n'envoie plus la sienne.
#[test]
fn refusals_and_losses_end_their_requests() {
    let mut requests = SearchRequests::default();
    requests.submit(request(1, 1, 1));
    requests.submit(request(1, 2, 2));
    assert_eq!(requests.refused(2), None);
    assert_eq!(requests.refused(1), Some(request(1, 1, 1)));
    assert_eq!(requests.next(), Some(request(1, 2, 2)));
    requests.submit(request(1, 3, 3));
    assert_eq!(requests.lost(ServerId(2)), None);
    assert_eq!(requests.lost(ServerId(1)), Some(request(1, 2, 2)));
    assert_eq!(requests.next(), None);
    requests.submit(request(1, 4, 4));
    requests.submit(request(1, 5, 5));
    requests.drop_queued();
    assert_eq!(requests.answered(ServerId(1)), Some(request(1, 4, 4)));
    assert_eq!(requests.next(), None);
}
