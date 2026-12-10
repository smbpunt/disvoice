//! Échap et la bande de réponse (F211) : ce qui est ouvert par-dessus se
//! ferme d'abord (liste des pseudos, complétion `:nom:`, sélecteur
//! d'emojis, modification d'un message) ; une bande cachée derrière la
//! vue d'appel n'est pas annulée.

use disvoice_protocol::Role;

use super::call::in_call;
use super::pins::{DONE, SERVER, chat, opened, page};
use super::replies::created;
use super::{ANNONCES, Harness, ME, SALON, channel, message, message_id};
use crate::app::intent::{Field, Intent, ReactIntent, ReplyIntent};
use crate::app::view::CenterView;

fn start(harness: &mut Harness, id: u64) {
    harness.intent(Intent::Reply(ReplyIntent::Start(message_id(id))));
}

fn has_band(harness: &Harness) -> bool {
    chat(harness).composer.reply.is_some()
}

fn suggested(harness: &Harness) -> bool {
    !chat(harness).composer.suggestions.is_empty()
}

/// F113, F204, F211 : Échap ferme la liste des pseudos, puis celle des
/// emojis, sans toucher à la bande ; un Échap de plus l'annule.
#[test]
fn escape_closes_the_lists_before_the_band() {
    let mut harness = opened(Role::Member);
    start(&mut harness, 160);
    harness.intent(Intent::Edit(Field::Composer, "@bo".into()));
    assert!(suggested(&harness), "liste des pseudos");
    harness.intent(Intent::Cancel);
    assert!(!suggested(&harness));
    assert!(has_band(&harness));
    harness.intent(Intent::Edit(Field::Composer, "ok :smile".into()));
    assert!(suggested(&harness), "liste des emojis");
    harness.intent(Intent::Cancel);
    assert!(!suggested(&harness));
    assert!(has_band(&harness));
    harness.intent(Intent::Cancel);
    assert!(!has_band(&harness));
    assert_eq!(chat(&harness).composer.draft.text, "ok :smile");
}

/// F203, F33, F211 : Échap ferme le sélecteur d'emojis, puis annule la
/// modification (la bande revient), puis annule la bande.
#[test]
fn escape_goes_picker_then_edit_then_band() {
    let mut harness = opened(Role::Member);
    created(&mut harness, message(201, ANNONCES, ME));
    start(&mut harness, 160);
    harness.intent(Intent::StartEdit(message_id(201)));
    harness.intent(Intent::React(ReactIntent::OpenForDraft));
    assert!(chat(&harness).picker.is_some());
    harness.intent(Intent::Cancel);
    assert!(chat(&harness).picker.is_none());
    assert!(chat(&harness).composer.editing, "toujours en modification");
    assert!(!has_band(&harness));
    harness.intent(Intent::Cancel);
    assert!(!chat(&harness).composer.editing);
    assert!(has_band(&harness));
    harness.intent(Intent::Cancel);
    assert!(!has_band(&harness));
}

/// F211, F184 : derrière la vue d'appel, Échap n'annule pas la bande du
/// chat caché ; elle est là au retour sur ce chat.
#[test]
fn escape_keeps_a_band_hidden_behind_the_call_view() {
    let mut harness = in_call();
    harness.intent(Intent::SelectChannel(channel(SALON)));
    harness.message(SERVER, page(SALON, (1, 3), DONE));
    start(&mut harness, 2);
    assert!(has_band(&harness));
    let back = chat(&harness).call.back_to_call().expect("bouton");
    harness.intent(back);
    assert!(matches!(harness.server_view().center, CenterView::Call(_)));
    harness.intent(Intent::Cancel);
    harness.intent(Intent::SelectChannel(channel(SALON)));
    assert!(has_band(&harness));
}
