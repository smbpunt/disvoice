//! Liste des épinglés et demandes en cours (F218), sans réseau.

use disvoice_protocol::{
    ChannelId, ChatMessage, HistoryState, MentionSet, MessageBody, MessageId, Nickname, PinState,
    Timestamp, UserId,
};

use super::{PinAnswer, PinList, PinRefusal, PinRequests, Pinned};

const MORE: HistoryState = HistoryState::More;
const DONE: HistoryState = HistoryState::Complete;

fn id(id: u64) -> MessageId {
    MessageId::new(id).expect("message")
}

fn channel(id: u64) -> ChannelId {
    ChannelId::new(id).expect("canal")
}

fn message(number: u64, body: &str, pin: PinState) -> ChatMessage {
    ChatMessage {
        id: id(number),
        channel_id: channel(1),
        author_id: UserId::new(2).expect("auteur"),
        author_nickname: Nickname::new("bob").expect("pseudo"),
        body: MessageBody::new(body).expect("texte"),
        created_at: Timestamp(1_795_784_709_000),
        edited_at: None,
        mentions: MentionSet::none(),
        pin,
        reply: None,
    }
}

/// Épinglés `ids`, du plus récent au plus ancien comme dans `pins`.
fn pinned(ids: &[u64]) -> Vec<ChatMessage> {
    ids.iter()
        .map(|number| message(*number, &format!("épinglé {number}"), PinState::Pinned))
        .collect()
}

fn ids(list: &PinList) -> Vec<u64> {
    list.messages().map(|message| message.id.get()).collect()
}

/// F218 : la première page remplace la liste, du plus récent au plus
/// ancien ; la suivante ajoute les plus anciens, puis plus rien à
/// demander.
#[test]
fn pages_fill_the_list_newest_first() {
    let mut list = PinList::default();
    assert!(!list.loaded());
    assert_eq!(list.next_page(), None);
    list.page(None, &pinned(&[40, 30]), MORE);
    assert_eq!(ids(&list), [40, 30]);
    assert_eq!(list.next_page(), Some(id(30)));
    list.page(Some(id(30)), &pinned(&[20, 10]), DONE);
    assert_eq!(ids(&list), [40, 30, 20, 10]);
    assert_eq!(list.next_page(), None);
    // Redemandée, la première page remplace tout.
    list.page(None, &pinned(&[40]), DONE);
    assert_eq!(ids(&list), [40]);
}

/// Une page suivante pour une liste sans première page est ignorée, et
/// elle ne prend que ce qui précède son curseur.
#[test]
fn a_following_page_only_extends_a_loaded_list() {
    let mut list = PinList::default();
    list.page(Some(id(30)), &pinned(&[20]), DONE);
    assert!(!list.loaded() && ids(&list).is_empty());
    list.page(None, &pinned(&[40, 30]), MORE);
    list.page(Some(id(30)), &pinned(&[35, 20]), DONE);
    assert_eq!(ids(&list), [40, 30, 20]);
}

/// F218 : un épinglé chargé dans le fil entre tout de suite ; inconnu, la
/// liste est à redemander ; plus ancien que les chargés quand il en
/// reste, ou avant la première page, une page à venir le contiendra.
#[test]
fn a_pinned_message_enters_the_list() {
    let mut list = PinList::default();
    assert_eq!(list.pinned(id(5), None), Pinned::Nothing);
    list.page(None, &pinned(&[40, 30]), MORE);
    let loaded = message(50, "nouveau", PinState::Unpinned);
    assert_eq!(list.pinned(id(50), Some(&loaded)), Pinned::Nothing);
    assert_eq!(ids(&list), [50, 40, 30]);
    assert_eq!(
        list.messages().next().map(|first| first.pin),
        Some(PinState::Pinned)
    );
    assert_eq!(list.pinned(id(35), None), Pinned::Reload);
    assert_eq!(list.pinned(id(20), None), Pinned::Nothing);
    assert_eq!(list.pinned(id(40), None), Pinned::Nothing);
}

/// F219 : désépinglé ou supprimé, il sort de la liste ; modifié, son texte
/// suit ; modifié alors qu'on le dit désépinglé, il sort.
#[test]
fn the_list_follows_unpins_deletions_and_edits() {
    let mut list = PinList::default();
    list.page(None, &pinned(&[40, 30, 20]), DONE);
    list.removed(id(30));
    assert_eq!(ids(&list), [40, 20]);
    list.edited(&message(40, "corrigé", PinState::Pinned));
    assert_eq!(
        list.messages().next().map(|first| first.body.as_str()),
        Some("corrigé")
    );
    list.edited(&message(99, "inconnu", PinState::Pinned));
    assert_eq!(ids(&list), [40, 20]);
    list.edited(&message(20, "plus épinglé", PinState::Unpinned));
    assert_eq!(ids(&list), [40]);
}

/// Une page répond à la plus ancienne demande en cours pour son canal ;
/// une demande refusée n'en attend plus ; une page que rien n'attend
/// n'est rattachée à rien.
#[test]
fn pages_answer_requests_in_order() {
    let mut requests = PinRequests::default();
    assert_eq!(requests.answered(channel(1), None), PinAnswer::Unexpected);
    requests.sent(channel(1), None);
    requests.sent(channel(2), None);
    requests.sent(channel(1), Some(id(30)));
    assert!(requests.waiting(channel(2)));
    assert_eq!(
        requests.answered(channel(1), Some(id(40))),
        PinAnswer::Page(None)
    );
    assert_eq!(requests.refused(channel(2), None), PinRefusal::Known);
    assert!(!requests.waiting(channel(2)));
    assert_eq!(
        requests.answered(channel(1), Some(id(20))),
        PinAnswer::Page(Some(id(30)))
    );
    assert!(!requests.waiting(channel(1)));
    // Une demande d'un autre canal, devant, dont le refus n'est pas
    // encore arrivé, est oubliée.
    requests.sent(channel(2), None);
    requests.sent(channel(1), None);
    assert_eq!(requests.answered(channel(1), None), PinAnswer::Page(None));
    assert!(!requests.waiting(channel(2)));
}

/// Une redemande de la première page rend caduques les demandes
/// précédentes du canal : leurs pages sont ignorées.
#[test]
fn a_new_first_page_makes_older_requests_stale() {
    let mut requests = PinRequests::default();
    requests.sent(channel(1), Some(id(30)));
    requests.sent(channel(1), None);
    assert_eq!(
        requests.answered(channel(1), Some(id(20))),
        PinAnswer::Stale
    );
    assert_eq!(
        requests.answered(channel(1), Some(id(40))),
        PinAnswer::Page(None)
    );
    assert!(!requests.waiting(channel(1)));
}

/// Refus arrivé après la page suivante : une page qui ne peut pas suivre
/// le curseur fait tenir sa demande pour refusée, et le refus, arrivé
/// ensuite, la retrouve ; une page qui aurait pu le suivre lui est
/// rattachée, et le refus dit alors qu'elle a été mal lue. Dans les deux
/// cas, plus rien n'est attendu.
#[test]
fn a_late_refusal_never_leaves_a_request_waiting() {
    let mut requests = PinRequests::default();
    requests.sent(channel(1), Some(id(30)));
    requests.sent(channel(1), None);
    assert_eq!(
        requests.answered(channel(1), Some(id(40))),
        PinAnswer::Page(None)
    );
    assert_eq!(
        requests.refused(channel(1), Some(id(30))),
        PinRefusal::Known
    );
    assert!(!requests.waiting(channel(1)));
    requests.sent(channel(1), Some(id(30)));
    requests.sent(channel(1), None);
    assert_eq!(
        requests.answered(channel(1), Some(id(15))),
        PinAnswer::Stale
    );
    assert_eq!(
        requests.refused(channel(1), Some(id(30))),
        PinRefusal::Misread
    );
    assert!(!requests.waiting(channel(1)));
}

/// Tous les chargés partis alors qu'il en reste : la liste est à
/// redemander ; quand il n'en reste pas, elle est vide.
#[test]
fn an_emptied_list_with_older_pins_is_exhausted() {
    let mut list = PinList::default();
    list.page(None, &pinned(&[40, 30]), MORE);
    list.removed(id(40));
    assert!(!list.exhausted());
    list.removed(id(30));
    assert!(list.exhausted());
    list.page(None, &pinned(&[]), DONE);
    assert!(!list.exhausted());
}
