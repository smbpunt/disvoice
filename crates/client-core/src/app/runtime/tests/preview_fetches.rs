//! F388, F427: the pictures of a link preview come from the server of the
//! message alone, by their identifiers (`GET /previews/<id>`), through the
//! transport of the files; each is decoded once under the bounds of its
//! use, and one beyond them is refused by the client.

use std::io::Cursor;
use std::sync::Arc;

use disvoice_protocol::{ChannelId, PreviewPictureId};
use image::{ImageFormat, Rgba, RgbaImage};

use super::super::transfers::{Order, Transfers};
use super::transfer_driver::{access, next};
use crate::app::model::transfers::TransferEvent;
use crate::app::model::transfers::pictures::{FetchOrder, FetchPart};
use crate::files::picture_id::PictureId;
use crate::files::transfer::fake::FakeTransport;
use crate::files::transfer::{MAX_PREVIEW_PICTURE_BYTES, Remote};
use crate::i18n::TransferWhy;
use crate::servers::ServerId;
use crate::servers::files::SessionHold;

fn id(value: &str) -> PreviewPictureId {
    PreviewPictureId::new(value).unwrap_or_else(|error| panic!("{error}"))
}

fn order(picture: &str, part: FetchPart) -> FetchOrder {
    FetchOrder {
        place: (
            ServerId(1),
            ChannelId::new(1).unwrap_or_else(|error| panic!("{error}")),
        ),
        picture: PictureId::Preview(id(picture)),
        part,
        size: MAX_PREVIEW_PICTURE_BYTES,
    }
}

/// A PNG of these sides.
fn png(width: u32, height: u32) -> Vec<u8> {
    let picture = RgbaImage::from_pixel(width, height, Rgba([10, 20, 30, 255]));
    let mut bytes = Cursor::new(Vec::new());
    picture
        .write_to(&mut bytes, ImageFormat::Png)
        .unwrap_or_else(|error| panic!("{error}"));
    bytes.into_inner()
}

/// Fetches `order` with `fake` serving `bytes`; its outcome.
async fn fetched(fake: &FakeTransport, order: FetchOrder, bytes: &[u8]) -> TransferEvent {
    fake.serve(bytes);
    let mut transfers = Transfers::new(Arc::new(fake.clone()));
    let hold = SessionHold::new();
    transfers.queue(Order::Fetch(order));
    let Some(Order::Fetch(order)) = transfers.next_startable() else {
        panic!("fetch not startable");
    };
    transfers.start_fetch(order, access(&hold));
    next(&mut transfers).await
}

/// The thumbnail and the display version are asked for by their
/// identifiers, nothing else: no address.
#[tokio::test]
async fn preview_pictures_are_asked_by_their_identifiers() {
    let fake = FakeTransport::held();
    let small = png(40, 30);
    let event = fetched(&fake, order("t1", FetchPart::Thumbnail), &small).await;
    assert!(
        matches!(&event, TransferEvent::Fetched { bytes, .. } if bytes[..] == small[..]),
        "{event:?}"
    );
    let event = fetched(&fake, order("p1", FetchPart::Whole), &small).await;
    assert!(matches!(event, TransferEvent::Fetched { .. }), "{event:?}");
    assert_eq!(fake.thumbnails(), [Remote::Preview(id("t1"))]);
    assert_eq!(fake.downloads(), [Remote::Preview(id("p1"))]);
    assert_eq!(Remote::Preview(id("p1")).path(), "/previews/p1");
}

/// F427: a picture of a preview beyond the bounds of its use (the server
/// is never supposed to send one) is refused by the client, as one that
/// does not decode: the card shows no thumbnail.
#[tokio::test]
async fn a_preview_picture_beyond_its_bounds_is_refused() {
    let fake = FakeTransport::held();
    // 1,025 px: beyond a thumbnail (1,024), within the viewer.
    let wide = png(1_025, 4);
    let event = fetched(&fake, order("t1", FetchPart::Thumbnail), &wide).await;
    assert!(
        matches!(
            event,
            TransferEvent::FetchFailed {
                why: TransferWhy::Unreadable,
                ..
            }
        ),
        "{event:?}"
    );
    let event = fetched(&fake, order("p1", FetchPart::Whole), &wide).await;
    assert!(matches!(event, TransferEvent::Fetched { .. }), "{event:?}");
    // 8,193 px: beyond the viewer too.
    let huge = png(8_193, 1);
    let event = fetched(&fake, order("p2", FetchPart::Whole), &huge).await;
    assert!(
        matches!(event, TransferEvent::FetchFailed { .. }),
        "{event:?}"
    );
    let event = fetched(&fake, order("t2", FetchPart::Thumbnail), b"not a picture").await;
    assert!(
        matches!(event, TransferEvent::FetchFailed { .. }),
        "{event:?}"
    );
}
