use disvoice_client_core::app::{MessageId, MessagePinView, RichText};

use super::place::top_after;
use super::*;

fn message(id: u64, body: &str) -> MessageView {
    MessageView {
        id: MessageId::new(id).unwrap(),
        author: String::new(),
        time: String::new(),
        body: body.to_owned(),
        text: RichText::default(),
        mentions_me: false,
        quote: None,
        can_reply: false,
        edited: false,
        own: false,
        can_edit: false,
        can_delete: false,
        editing: false,
        focused: false,
        reactions: disvoice_client_core::app::ReactionsView::default(),
        pin: MessagePinView::default(),
    }
}

fn top(item: usize, offset: f32) -> Top {
    Top {
        item,
        offset: px(offset),
    }
}

/// Bascule de la mise en forme : tous les messages changent, à nombre
/// égal ; la lecture ne bouge pas.
#[test]
fn a_formatting_switch_keeps_the_reading_place() {
    let all = range(0, 20, 20);
    assert_eq!(top_after(top(6, 30.), 22, &all), Some(top(6, 30.)));
    assert_eq!(top_after(top(0, 12.), 22, &all), Some(top(0, 12.)));
}

/// Le message du haut, à moitié défilé, est modifié (ou un spoiler y
/// est révélé) : il reste en haut, au même décalage.
#[test]
fn an_edited_top_message_keeps_the_reading_place() {
    // Message 2 = élément 3.
    assert_eq!(
        top_after(top(3, 40.), 12, &range(2, 3, 3)),
        Some(top(3, 40.))
    );
    // Un message plus haut supprimé : la lecture remonte d'un élément.
    assert_eq!(
        top_after(top(5, 40.), 12, &range(1, 2, 1)),
        Some(top(4, 40.))
    );
    // Le message du haut supprimé : le suivant prend sa place.
    assert_eq!(
        top_after(top(3, 40.), 12, &range(2, 3, 2)),
        Some(top(3, 0.))
    );
}

/// En bas, la liste suit le bas : rien à reposer.
#[test]
fn at_the_bottom_the_list_stays_at_the_bottom() {
    assert_eq!(top_after(top(12, 0.), 12, &range(10, 10, 11)), None);
    assert_eq!(top_after(top(12, 0.), 12, &range(0, 10, 10)), None);
}

/// F32 : une page plus ancienne ne déplace pas ce qu'on lit, que le
/// haut soit sur un message ou sur la ligne « Charger plus ancien ».
#[test]
fn an_older_page_keeps_the_reading_place() {
    let older = range(0, 0, 50);
    assert_eq!(top_after(top(4, 25.), 12, &older), Some(top(54, 25.)));
    assert_eq!(top_after(top(0, 8.), 12, &older), Some(top(51, 0.)));
}

/// F32, F214 : une page plus récente, ajoutée sous ce qu'on lit, ne le
/// déplace pas.
#[test]
fn a_newer_page_keeps_the_reading_place() {
    assert_eq!(
        top_after(top(4, 25.), 12, &range(10, 10, 60)),
        Some(top(4, 25.))
    );
}

/// F35, F214 : en bas, un message arrivé fait suivre le bas ; une page
/// plus récente ne déplace rien (le modèle place le fil sur son début) ;
/// ailleurs, rien ne bouge.
#[test]
fn the_bottom_is_followed_only_for_arrived_messages() {
    // 10 messages, lignes du haut et du bas : 12 éléments.
    let bottom = top(12, 0.);
    assert_eq!(
        next_top(bottom, 12, 13, &range(10, 10, 11), true),
        Some(top(13, 0.))
    );
    assert_eq!(next_top(bottom, 12, 62, &range(10, 10, 60), false), None);
    assert_eq!(next_top(bottom, 12, 12, &range(3, 4, 4), false), None);
    assert_eq!(
        next_top(top(4, 25.), 12, 62, &range(10, 10, 60), false),
        Some(top(4, 25.))
    );
}

/// F35, F214 : la place du fil est rapportée après chaque défilement posé
/// ou remise à zéro, même inchangée, puis seulement quand elle change ;
/// jamais avant un premier défilement demandé, auquel elle se rattache.
#[test]
fn the_reading_is_reported_after_each_order_and_on_change() {
    let nothing = Reported::default();
    assert_eq!(decide(Reading::Bottom, nothing, Trigger::Frame(0)), None);
    // Liste de numéro 7, dessinée telle quelle.
    let applied = Reported {
        applied: Some(4),
        sent: Some(Reading::Bottom),
        generation: 7,
        drawn: 7,
    };
    let report = |reading| Some(ScrollReport { serial: 4, reading });
    assert_eq!(
        decide(Reading::Bottom, applied, Trigger::Frame(7)),
        report(Reading::Bottom)
    );
    assert_eq!(decide(Reading::Bottom, applied, Trigger::User), None);
    assert_eq!(
        decide(Reading::Above, applied, Trigger::User),
        report(Reading::Above)
    );
    let fresh = Reported {
        sent: None,
        ..applied
    };
    assert_eq!(
        decide(Reading::Bottom, fresh, Trigger::User),
        report(Reading::Bottom)
    );
}

/// F35, F214 : la liste a changé après le dessin qui a demandé le rapport
/// (page `around` arrivée, nouvel ordre appliqué, éléments pas encore
/// mesurés) : ni ce rapport ni un défilement de l'utilisateur ne partent
/// avec le nouveau numéro ; le dessin suivant rapportera la vraie place.
#[test]
fn nothing_is_reported_from_an_undrawn_list() {
    // Dessin de la liste 7 ; puis remplacement et ordre 5 : liste 9.
    let changed = Reported {
        applied: Some(5),
        sent: Some(Reading::Above),
        generation: 9,
        drawn: 7,
    };
    assert_eq!(decide(Reading::Bottom, changed, Trigger::Frame(7)), None);
    assert_eq!(decide(Reading::Bottom, changed, Trigger::User), None);
    // Dessinée à son tour : le rapport suivant part.
    let drawn = Reported {
        drawn: 9,
        ..changed
    };
    assert_eq!(
        decide(Reading::Bottom, drawn, Trigger::Frame(9)),
        Some(ScrollReport {
            serial: 5,
            reading: Reading::Bottom
        })
    );
}

fn range(start: usize, old_end: usize, new_end: usize) -> Changed {
    Changed {
        start,
        old_end,
        new_end,
    }
}

/// Message reçu, page plus ancienne, message modifié, message supprimé :
/// seul ce qui change est remesuré.
#[test]
fn only_changed_messages_are_replaced() {
    let base = [message(1, "a"), message(2, "b"), message(3, "c")];
    let mut appended = base.to_vec();
    appended.push(message(4, "d"));
    assert_eq!(changed(&base, &appended), range(3, 3, 4));
    let mut older = vec![message(9, "z")];
    older.extend(base.iter().cloned());
    assert_eq!(changed(&base, &older), range(0, 0, 1));
    let edited = [message(1, "a"), message(2, "B"), message(3, "c")];
    assert_eq!(changed(&base, &edited), range(1, 2, 2));
    let deleted = [message(1, "a"), message(3, "c")];
    assert_eq!(changed(&base, &deleted), range(1, 2, 1));
    assert!(changed(&base, &base).is_empty());
    assert!(changed(&[], &[]).is_empty());
}

/// F214 : un défilement demandé est appliqué une fois, à son message.
#[test]
fn a_scroll_order_points_at_its_message_once() {
    let shown = [message(4, "a"), message(7, "b"), message(9, "c")];
    let order = |serial, to| ScrollOrder { serial, to };
    let to = ScrollTo::Message(MessageId::new(7).unwrap());
    assert_eq!(target(&shown, order(3, to), Some(2)), Some(Target::Item(2)));
    assert_eq!(target(&shown, order(3, to), Some(3)), None);
    assert_eq!(
        target(&shown, order(4, ScrollTo::Bottom), Some(3)),
        Some(Target::Bottom)
    );
    let gone = ScrollTo::Message(MessageId::new(8).unwrap());
    assert_eq!(target(&shown, order(5, gone), Some(4)), None);
}
