//! Pictures of the link previews in the model (F386, F388, F393, F396,
//! F427): the thumbnail of a card and the image of a direct link go
//! through the thumbnails of the thread, by their identifiers only; the
//! viewer opens on the display version, without the actions of a file;
//! nothing is asked for while the preview is hidden.

use std::sync::Arc;

use disvoice_protocol::{FeatureState, ServerFeatures, ServerMessage};

use super::super::{ANNONCES, channel, message_id};
use super::{Harness, SERVER, URL, add, card, harness, post, served, shown, with_preview};
use crate::app::command::Command;
use crate::app::intent::{FilesIntent, Intent, LinkPreviewIntent, PictureIntent};
use crate::app::model::transfers::TransferEvent;
use crate::app::model::transfers::pictures::FetchPart;
use crate::app::view::{ImageViewerView, LinkPreviewView, PictureView, ThumbnailView, WholeView};
use crate::files::picture_id::PictureId;
use crate::files::transfer::MAX_PREVIEW_PICTURE_BYTES;
use crate::i18n::TransferWhy;
use crate::state::preview_fixtures::image;

/// The thread drew these pictures.
fn near(harness: &mut Harness, ids: &[&str]) -> Vec<Command> {
    let near = ids.iter().map(|id| served(id)).collect();
    harness.intent(Intent::Files(FilesIntent::Pictures(PictureIntent::Near(
        near,
    ))))
}

/// Pictures of previews asked for, with their part and size.
fn asked(commands: &[Command]) -> Vec<(PictureId, FetchPart, u64)> {
    commands
        .iter()
        .filter_map(|command| match command {
            Command::Fetch(order) => Some((order.picture.clone(), order.part, order.size)),
            _ => None,
        })
        .collect()
}

/// Pictures of previews no longer wanted.
fn cancelled(commands: &[Command]) -> Vec<PictureId> {
    commands
        .iter()
        .filter_map(|command| match command {
            Command::CancelFetch { picture, .. } => Some(picture.clone()),
            _ => None,
        })
        .collect()
}

fn thumbnail(id: &str) -> Vec<(PictureId, FetchPart, u64)> {
    vec![(served(id), FetchPart::Thumbnail, 0)]
}

/// The engine tells the outcome of a fetch.
fn outcome(harness: &mut Harness, id: &str, part: FetchPart, bytes: Option<&[u8]>) {
    let (place, picture) = ((SERVER, channel(ANNONCES)), served(id));
    let event = match bytes {
        Some(bytes) => TransferEvent::Fetched {
            place,
            picture,
            part,
            bytes: Arc::from(bytes),
        },
        None => TransferEvent::FetchFailed {
            place,
            picture,
            part,
            why: TransferWhy::Unreadable,
        },
    };
    harness.model.transfer_event(event, &harness.states);
}

fn direct_image(harness: &Harness) -> PictureView {
    match shown(harness, 10).link_preview {
        Some(LinkPreviewView::Image(image)) => image.image,
        other => panic!("image expected, got {other:?}"),
    }
}

fn viewer(harness: &Harness) -> Option<ImageViewerView> {
    harness
        .server_view()
        .chat()
        .and_then(|chat| chat.viewer.clone())
}

/// Bob's message 10 with the image of a direct link.
fn with_image() -> Harness {
    let mut harness = harness();
    let url = "https://exemple.fr/chat.png";
    post(&mut harness, 10, url);
    add(&mut harness, 10, image(url, "exemple.fr"));
    harness
}

/// F388, F427: the thumbnail of a card is asked for once, by its
/// identifier, when the thread draws it; it fills its box when it arrives.
/// One that cannot come (refused, undecodable) leaves the card without a
/// thumbnail, with no message.
#[test]
fn the_thumbnail_of_a_card_comes_by_its_identifier() {
    let mut harness = with_preview(URL);
    assert_eq!(asked(&near(&mut harness, &["t1"])), thumbnail("t1"));
    assert!(asked(&near(&mut harness, &["t1"])).is_empty(), "asked once");
    let waiting = card(&harness, 10).and_then(|card| card.thumbnail);
    assert_eq!(waiting.map(|thumbnail| thumbnail.bytes), Some(None));
    outcome(&mut harness, "t1", FetchPart::Thumbnail, Some(b"jpeg"));
    let arrived = card(&harness, 10).and_then(|card| card.thumbnail);
    assert_eq!(
        arrived.and_then(|thumbnail| thumbnail.bytes).as_deref(),
        Some(&b"jpeg"[..])
    );
    let mut harness = with_preview(URL);
    near(&mut harness, &["t1"]);
    outcome(&mut harness, "t1", FetchPart::Thumbnail, None);
    let card = card(&harness, 10).expect("the card stays");
    assert_eq!(card.thumbnail, None);
    assert_eq!(card.title, "Un titre");
}

/// F386: the image of a direct link is drawn as an attached image; a click
/// opens the viewer on its display version (at most 1 MiB, asked for by its
/// identifier), alone, without the actions of a file: no arrows, no "Save
/// as", the domain for a name.
#[test]
fn the_image_of_a_direct_link_opens_in_the_viewer() {
    let mut harness = with_image();
    assert_eq!(asked(&near(&mut harness, &["t3"])), thumbnail("t3"));
    outcome(&mut harness, "t3", FetchPart::Thumbnail, Some(b"png"));
    let image = direct_image(&harness);
    assert_eq!(
        image.thumbnail,
        ThumbnailView::Ready(Arc::from(&b"png"[..]))
    );
    let opened = harness.intent(image.open);
    let whole = vec![(served("p3"), FetchPart::Whole, MAX_PREVIEW_PICTURE_BYTES)];
    assert_eq!(asked(&opened), whole);
    let shown = viewer(&harness).expect("viewer open");
    assert_eq!(shown.shown, served("p3"));
    assert_eq!(shown.name, "exemple.fr");
    assert_eq!(shown.size, (1_600, 800));
    assert_eq!(shown.file, None, "no action of a file");
    assert_eq!(
        (shown.previous, shown.next, shown.position),
        (None, None, None)
    );
    assert!(matches!(shown.picture, WholeView::Loading(_)));
    outcome(&mut harness, "p3", FetchPart::Whole, Some(b"big"));
    let shown = viewer(&harness).expect("viewer open");
    assert_eq!(shown.picture, WholeView::Ready(Arc::from(&b"big"[..])));
    assert!(
        harness.intent(Intent::Cancel).is_empty(),
        "nothing on its way"
    );
    assert_eq!(viewer(&harness), None);
}

/// F393: a preview whose link is in a spoiler has nothing asked for, even
/// if the thread said its picture was near; revealed, the next draw asks.
#[test]
fn nothing_is_asked_under_a_spoiler_until_revealed() {
    let mut harness = with_preview(&format!("regarde ||{URL}||"));
    assert!(asked(&near(&mut harness, &["t1"])).is_empty());
    let revealed = harness.intent(Intent::RevealSpoiler(message_id(10), 0));
    assert_eq!(asked(&revealed), thumbnail("t1"), "it was near");
    assert!(asked(&near(&mut harness, &["t1"])).is_empty(), "asked once");
}

/// F396: "Hide link previews" ticked, nothing is asked for and what was on
/// its way stops, the viewer of a direct link included; unticked, the
/// picture is asked for again.
#[test]
fn hide_link_previews_asks_for_nothing() {
    let mut harness = with_image();
    near(&mut harness, &["t3"]);
    harness.intent(direct_image(&harness).open);
    let toggle = Intent::LinkPreview(LinkPreviewIntent::ToggleHidden);
    let hidden = harness.intent(toggle.clone());
    let mut stopped = cancelled(&hidden);
    stopped.sort_unstable();
    assert_eq!(stopped, [served("p3"), served("t3")]);
    assert_eq!(viewer(&harness), None);
    assert!(asked(&near(&mut harness, &["t3"])).is_empty());
    let shown = harness.intent(toggle);
    assert_eq!(asked(&shown), thumbnail("t3"));
}

/// F399 on the client: previews disabled by the server, nothing is asked.
#[test]
fn a_server_that_disables_them_has_nothing_asked() {
    let mut harness = with_preview(URL);
    let features = ServerFeatures {
        link_previews: FeatureState::Disabled,
        ..ServerFeatures::default()
    };
    harness.message(
        SERVER,
        ServerMessage::Direct(disvoice_protocol::DirectEvent::ServerFeaturesChanged { features }),
    );
    assert!(asked(&near(&mut harness, &["t1"])).is_empty());
}
