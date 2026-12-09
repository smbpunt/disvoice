//! Fenêtre de messages : pages attendues, pages en retard, messages en
//! direct, fenêtre détachée (F32, F35, F214).

use disvoice_protocol::{
    ChannelId, ChatMessage, HistoryAnchor, HistoryState, MessageBody, MessageId, Nickname,
    Timestamp, UserId,
};

use super::{MessageWindow, Page, WindowPlace};

fn id(value: u64) -> MessageId {
    MessageId::new(value).unwrap()
}

fn message(value: u64) -> ChatMessage {
    ChatMessage {
        id: id(value),
        channel_id: ChannelId::new(1).unwrap(),
        author_id: UserId::new(2).unwrap(),
        author_nickname: Nickname::new("bob").unwrap(),
        body: MessageBody::new("texte").unwrap(),
        created_at: Timestamp(0),
        edited_at: None,
        mentions: disvoice_protocol::MentionSet::none(),
        pin: disvoice_protocol::PinState::Unpinned,
        reply: None,
    }
}

/// Messages `from..=to`, du plus récent au plus ancien, comme le serveur.
fn messages(from: u64, to: u64) -> Vec<ChatMessage> {
    (from..=to).rev().map(message).collect()
}

fn page(messages: &[ChatMessage], older: HistoryState, newer: HistoryState) -> Page<'_> {
    Page {
        messages,
        older,
        newer,
    }
}

fn ids(window: &MessageWindow) -> Vec<u64> {
    window.messages().map(|message| message.id.get()).collect()
}

const MORE: HistoryState = HistoryState::More;
const DONE: HistoryState = HistoryState::Complete;

fn around(value: u64) -> HistoryAnchor {
    HistoryAnchor::Around {
        message_id: id(value),
    }
}

/// Fenêtre détachée sur 100..=149 (page `around 125`).
fn detached() -> MessageWindow {
    let mut window = MessageWindow::default();
    window.requested(around(125));
    let loaded = messages(100, 149);
    assert!(window.received(page(&loaded, MORE, MORE)));
    window
}

#[test]
fn a_page_nobody_asked_for_is_ignored() {
    let mut window = MessageWindow::default();
    let loaded = messages(1, 3);
    assert!(!window.received(page(&loaded, DONE, DONE)));
    assert!(ids(&window).is_empty());
}

/// F214 : le message visé est entouré, le fil est détaché, et un message
/// reçu en direct n'y entre pas (il laisserait un trou).
#[test]
fn a_jump_detaches_the_window_and_keeps_live_messages_out() {
    let mut window = MessageWindow::default();
    window.created(message(500));
    window.requested(around(125));
    let loaded = messages(100, 149);
    assert!(window.received(page(&loaded, MORE, MORE)));
    assert_eq!(window.place(), WindowPlace::Detached);
    assert_eq!(
        (window.oldest(), window.newest()),
        (Some(id(100)), Some(id(149)))
    );
    assert!(!window.start_reached());
    window.created(message(501));
    assert_eq!(window.newest(), Some(id(149)));
}

/// F32 : vers le bas, la suite rejoint les derniers messages ; les
/// messages reçus ensuite s'ajoutent.
#[test]
fn loading_newer_pages_reaches_the_latest_messages() {
    let mut window = detached();
    window.requested(HistoryAnchor::After {
        message_id: id(149),
    });
    let next = messages(150, 199);
    assert!(window.received(page(&next, MORE, MORE)));
    assert_eq!(window.place(), WindowPlace::Detached);
    window.requested(HistoryAnchor::After {
        message_id: id(199),
    });
    let last = messages(200, 210);
    assert!(window.received(page(&last, MORE, DONE)));
    assert_eq!(window.place(), WindowPlace::Latest);
    window.created(message(211));
    assert_eq!(window.newest(), Some(id(211)));
    assert_eq!(ids(&window).len(), 112);
}

/// F32 : vers le haut, jusqu'au début du canal, page courte comprise.
#[test]
fn loading_older_pages_reaches_the_start() {
    let mut window = detached();
    window.requested(HistoryAnchor::Before {
        message_id: id(100),
    });
    let short = messages(90, 99);
    assert!(window.received(page(&short, DONE, MORE)));
    assert!(window.start_reached());
    assert_eq!(window.oldest(), Some(id(90)));
    assert_eq!(window.place(), WindowPlace::Detached);
}

/// La suite demandée après un message supprimé depuis : la page touche
/// le nouveau bord, elle est prise.
#[test]
fn the_next_page_after_a_deleted_edge_is_taken() {
    let mut window = detached();
    window.requested(HistoryAnchor::After {
        message_id: id(149),
    });
    window.deleted(id(149));
    let next = messages(150, 160);
    assert!(window.received(page(&next, MORE, DONE)));
    assert_eq!(window.newest(), Some(id(160)));
    window.requested(HistoryAnchor::Before {
        message_id: id(100),
    });
    window.deleted(id(100));
    let older = messages(80, 99);
    assert!(window.received(page(&older, MORE, MORE)));
    assert_eq!(window.oldest(), Some(id(80)));
}

/// Une page en retard (requête remplacée par un saut) n'écrase rien.
#[test]
fn a_late_page_of_a_replaced_request_is_ignored() {
    let mut window = MessageWindow::default();
    window.requested(HistoryAnchor::Latest);
    window.requested(around(125));
    let latest = messages(451, 500);
    assert!(!window.received(page(&latest, MORE, DONE)));
    assert!(ids(&window).is_empty());
    let target = messages(100, 149);
    assert!(window.received(page(&target, MORE, MORE)));
    // Le saut suivant, puis la page du premier, revenue après coup.
    window.requested(around(300));
    assert!(!window.received(page(&target, MORE, MORE)));
    assert_eq!(window.oldest(), Some(id(100)));
    // Une page plus ancienne en retard ne se colle pas à la fenêtre.
    let mut window = detached();
    window.requested(HistoryAnchor::Before {
        message_id: id(100),
    });
    let stale = messages(120, 130);
    assert!(!window.received(page(&stale, MORE, MORE)));
}

/// Une page en retard qui contient le message visé forme une fenêtre
/// valable : elle est prise, et la vraie réponse ensuite ignorée.
#[test]
fn a_late_page_holding_the_target_is_a_valid_window() {
    let mut window = MessageWindow::default();
    window.requested(HistoryAnchor::Latest);
    window.requested(around(480));
    let latest = messages(451, 500);
    assert!(window.received(page(&latest, MORE, DONE)));
    assert_eq!(window.place(), WindowPlace::Latest);
    let answer = messages(455, 500);
    assert!(!window.received(page(&answer, MORE, DONE)));
}

/// Retour aux derniers messages : la fenêtre détachée ne change qu'à
/// l'arrivée de la page, qui la remplace (une demande qui échoue la laisse
/// telle quelle) ; les messages reçus ensuite s'y ajoutent.
#[test]
fn going_back_to_the_latest_replaces_a_detached_window() {
    let mut window = detached();
    window.requested(HistoryAnchor::Latest);
    assert_eq!(ids(&window).len(), 50);
    assert_eq!(window.place(), WindowPlace::Detached);
    // Reçu avant la réponse : la page le contient.
    window.created(message(500));
    let latest = messages(451, 500);
    assert!(window.received(page(&latest, MORE, DONE)));
    assert_eq!(window.place(), WindowPlace::Latest);
    assert_eq!(window.oldest(), Some(id(451)));
    window.created(message(501));
    assert_eq!(window.newest(), Some(id(501)));
    assert!(!window.start_reached());
}

/// Un message reçu en direct fenêtre détachée, puis une page « jusqu'au
/// bout » lue avant lui : la fenêtre ne rejoint pas les derniers messages
/// sans lui, elle reste détachée et la suite le ramène.
#[test]
fn a_complete_page_older_than_a_live_message_keeps_the_window_detached() {
    let mut window = detached();
    window.requested(HistoryAnchor::After {
        message_id: id(149),
    });
    window.created(message(170));
    let next = messages(150, 160);
    assert!(window.received(page(&next, MORE, DONE)));
    assert_eq!(window.place(), WindowPlace::Detached);
    window.requested(HistoryAnchor::After {
        message_id: id(160),
    });
    let rest = messages(161, 170);
    assert!(window.received(page(&rest, MORE, DONE)));
    assert_eq!(window.place(), WindowPlace::Latest);
    assert_eq!(window.newest(), Some(id(170)));
    // Même chose pour un saut dont la page dit « jusqu'au bout ».
    let mut window = detached();
    window.created(message(300));
    window.requested(around(120));
    let target = messages(100, 149);
    assert!(window.received(page(&target, MORE, DONE)));
    assert_eq!(window.place(), WindowPlace::Detached);
    // Supprimé depuis, il ne retient plus la fenêtre.
    window.deleted(id(300));
    window.requested(HistoryAnchor::After {
        message_id: id(149),
    });
    assert!(window.received(page(&[], MORE, DONE)));
    assert_eq!(window.place(), WindowPlace::Latest);
}

/// Des messages reçus en direct ne font pas une page : la fenêtre n'en a
/// reçu aucune tant qu'aucune n'est arrivée.
#[test]
fn live_messages_are_not_a_page() {
    let mut window = MessageWindow::default();
    window.created(message(9));
    assert!(!window.paged());
    window.requested(HistoryAnchor::Latest);
    let latest = messages(1, 9);
    assert!(window.received(page(&latest, DONE, DONE)));
    assert!(window.paged());
    assert_eq!(window.first_after(id(4)), Some(id(5)));
    assert_eq!(window.first_after(id(9)), None);
}

/// Les derniers messages joints à une fenêtre déjà aux derniers messages
/// gardent les pages plus anciennes chargées.
#[test]
fn the_latest_page_joins_a_latest_window() {
    let mut window = MessageWindow::default();
    window.requested(HistoryAnchor::Latest);
    let latest = messages(51, 100);
    assert!(window.received(page(&latest, MORE, DONE)));
    window.requested(HistoryAnchor::Before { message_id: id(51) });
    let older = messages(1, 50);
    assert!(window.received(page(&older, DONE, MORE)));
    window.requested(HistoryAnchor::Latest);
    let again = messages(52, 101);
    assert!(window.received(page(&again, MORE, DONE)));
    assert_eq!(ids(&window).len(), 101);
    assert!(window.start_reached());
}

/// Message modifié ou supprimé dans la fenêtre ; hors d'elle, rien.
#[test]
fn edits_and_deletions_follow_the_window() {
    let mut window = detached();
    let mut edited = message(120);
    edited.edited_at = Some(Timestamp(9));
    window.edited(edited.clone());
    window.edited(message(600));
    assert_eq!(window.get(id(120)), Some(&edited));
    assert_eq!(window.get(id(600)), None);
    window.deleted(id(120));
    assert_eq!(window.get(id(120)), None);
    assert_eq!(ids(&window).len(), 49);
}

/// `after` n'a de sens que pour une fenêtre détachée : une page qui
/// arriverait aux derniers messages ne s'y colle pas.
#[test]
fn an_after_page_needs_a_detached_window() {
    let mut window = MessageWindow::default();
    window.requested(HistoryAnchor::Latest);
    let latest = messages(1, 10);
    assert!(window.received(page(&latest, DONE, DONE)));
    window.requested(HistoryAnchor::After { message_id: id(10) });
    let next = messages(11, 12);
    assert!(!window.received(page(&next, MORE, DONE)));
}
