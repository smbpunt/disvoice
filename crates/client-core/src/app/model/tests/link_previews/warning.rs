//! F387: a click on the card opens "Open this link in your browser?" with
//! the normalized address of the preview, never anything else; "Cancel",
//! Escape and a click outside close it, "Open" closes it once the
//! interface handed the address to the browser.

use disvoice_protocol::{PreviewContent, PreviewTitle};

use super::super::message_id;
use super::{Harness, URL, add, harness, page, post, preview};
use crate::app::intent::{Intent, LinkPreviewIntent};
use crate::app::view::{LinkWarningView, ModalView};

fn ask(harness: &mut Harness, id: u64) {
    let commands = harness.intent(Intent::LinkPreview(LinkPreviewIntent::Ask(message_id(id))));
    assert!(
        commands.is_empty(),
        "nothing opened by the model: {commands:?}"
    );
}

fn warning(harness: &Harness) -> Option<LinkWarningView> {
    match harness.view().modal? {
        ModalView::OpenLink(warning) => Some(warning),
        other => panic!("warning expected, got {other:?}"),
    }
}

/// The address written in the message (`url`) and its normalized form
/// (`address`) differ: the warning shows and opens the latter (F417, A10).
#[test]
fn the_card_asks_before_opening_its_normalized_address() {
    let mut harness = harness();
    let url = "https://exemple.fr/Été";
    post(&mut harness, 10, url);
    let content = PreviewContent::Page {
        site_name: None,
        title: PreviewTitle::new("Été").unwrap(),
        description: None,
        thumbnail: None,
    };
    let normalized = "https://exemple.fr/%C3%89t%C3%A9";
    add(
        &mut harness,
        10,
        preview((url, normalized), "exemple.fr", content),
    );
    assert_eq!(warning(&harness), None);
    ask(&mut harness, 10);
    let shown = warning(&harness).expect("warning");
    assert_eq!(shown.question, "Ouvrir ce lien dans votre navigateur ?");
    assert_eq!(shown.address, normalized);
    assert_eq!(shown.open.label, "Ouvrir");
    assert_eq!(shown.cancel.label, "Annuler");
    assert_eq!(shown.cancel.intent, Intent::Cancel);
    // "Open": the interface hands the address, then says so.
    assert!(harness.intent(shown.open.intent).is_empty());
    assert_eq!(warning(&harness), None);
}

#[test]
fn cancel_escape_and_outside_close_the_warning() {
    let mut harness = harness();
    post(&mut harness, 10, URL);
    add(&mut harness, 10, page(URL, "exemple.fr", "Un titre"));
    for closing in [Intent::Cancel, Intent::DismissOutside] {
        ask(&mut harness, 10);
        assert!(warning(&harness).is_some());
        harness.intent(closing);
        assert_eq!(warning(&harness), None);
    }
}

/// A message without a preview, unknown, or whose preview is hidden asks
/// nothing: the address of a hidden preview never shows.
#[test]
fn nothing_is_asked_for_a_preview_not_shown() {
    let mut harness = harness();
    post(&mut harness, 10, URL);
    ask(&mut harness, 10);
    ask(&mut harness, 99);
    assert_eq!(warning(&harness), None);
    post(&mut harness, 11, &format!("||{URL}||"));
    add(&mut harness, 11, page(URL, "exemple.fr", "Un titre"));
    ask(&mut harness, 11);
    assert_eq!(warning(&harness), None);
}
