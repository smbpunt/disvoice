//! F240 to F242: pictures fetched into memory by the transfers of the
//! engine: thumbnails and whole pictures, in line with the others, and
//! nothing fetched again once the session is over.

use std::sync::Arc;
use std::time::Duration;

use disvoice_protocol::{ChannelId, FileId};
use hyper::StatusCode;

use super::super::transfers::{Order, Transfers};
use super::transfer_driver::{access, next};
use crate::app::model::transfers::TransferEvent;
use crate::app::model::transfers::pictures::{FetchOrder, FetchPart};
use crate::files::picture_id::PictureId;
use crate::files::transfer::fake::{Answer, FakeTransport};
use crate::i18n::TransferWhy;
use crate::servers::ServerId;
use crate::servers::files::SessionHold;

fn fetch_order(file: u64, part: FetchPart, size: u64) -> FetchOrder {
    FetchOrder {
        place: (
            ServerId(1),
            ChannelId::new(1).unwrap_or_else(|error| panic!("{error}")),
        ),
        picture: FileId::new(file)
            .unwrap_or_else(|error| panic!("{error}"))
            .into(),
        part,
        size,
    }
}

fn file(id: u64) -> PictureId {
    FileId::new(id)
        .unwrap_or_else(|error| panic!("{error}"))
        .into()
}

fn start(transfers: &mut Transfers, order: FetchOrder, hold: &SessionHold) {
    transfers.queue(Order::Fetch(order));
    let Some(Order::Fetch(order)) = transfers.next_startable() else {
        panic!("fetch not startable");
    };
    transfers.start_fetch(order, access(hold));
}

#[tokio::test]
async fn a_thumbnail_and_a_whole_picture_come_into_memory() {
    let fake = FakeTransport::held();
    fake.serve(b"pixels");
    let mut transfers = Transfers::new(Arc::new(fake.clone()));
    let hold = SessionHold::new();
    start(
        &mut transfers,
        fetch_order(7, FetchPart::Thumbnail, 0),
        &hold,
    );
    let event = next(&mut transfers).await;
    let TransferEvent::Fetched {
        picture,
        part,
        bytes,
        ..
    } = event
    else {
        panic!("{event:?}");
    };
    assert_eq!((picture.clone(), part), (file(7), FetchPart::Thumbnail));
    assert_eq!(&bytes[..], b"pixels");
    assert_eq!(fake.thumbnails(), [picture.remote()]);
    start(&mut transfers, fetch_order(8, FetchPart::Whole, 6), &hold);
    let event = next(&mut transfers).await;
    assert!(
        matches!(
            event,
            TransferEvent::Fetched {
                part: FetchPart::Whole,
                ..
            }
        ),
        "{event:?}"
    );
    assert!(!transfers.active());
}

/// After a `401`, no thumbnail request leaves before the next session.
#[tokio::test]
async fn no_thumbnail_is_fetched_after_the_session_ends() {
    let fake = FakeTransport::held();
    fake.answer(Answer::Refuse(StatusCode::UNAUTHORIZED));
    let mut transfers = Transfers::new(Arc::new(fake.clone()));
    let hold = SessionHold::new();
    start(
        &mut transfers,
        fetch_order(7, FetchPart::Thumbnail, 0),
        &hold,
    );
    let event = next(&mut transfers).await;
    assert!(
        matches!(
            event,
            TransferEvent::FetchFailed {
                why: TransferWhy::Lost,
                ..
            }
        ),
        "{event:?}"
    );
    for file in 8..12 {
        start(
            &mut transfers,
            fetch_order(file, FetchPart::Thumbnail, 0),
            &hold,
        );
        let event = next(&mut transfers).await;
        assert!(
            matches!(event, TransferEvent::FetchFailed { .. }),
            "{event:?}"
        );
    }
    assert_eq!(fake.attempts(), 1, "one request, the refused one");
    // A closed session: nothing either.
    let ended = SessionHold::new();
    let life = access(&ended);
    drop(ended);
    transfers.queue(Order::Fetch(fetch_order(20, FetchPart::Thumbnail, 0)));
    let Some(Order::Fetch(order)) = transfers.next_startable() else {
        panic!("fetch not startable");
    };
    transfers.start_fetch(order, life);
    let _ = next(&mut transfers).await;
    assert_eq!(fake.attempts(), 1);
}

/// A thumbnail no longer wanted (another thread) leaves the line, or
/// stops, without an outcome.
#[tokio::test]
async fn a_cancelled_fetch_says_nothing() {
    let fake = FakeTransport::held();
    let mut transfers = Transfers::new(Arc::new(fake));
    let order = fetch_order(7, FetchPart::Thumbnail, 0);
    let (server, picture) = (order.place.0, order.picture.clone());
    transfers.queue(Order::Fetch(order));
    transfers.cancel_fetch(server, picture, FetchPart::Thumbnail);
    assert!(transfers.next_startable().is_none());
    let outcome = tokio::time::timeout(Duration::from_millis(100), transfers.next()).await;
    assert!(outcome.is_err(), "{outcome:?}");
}

/// A fetch already under way, cancelled: it stops, says nothing, and
/// leaves its place.
#[tokio::test]
async fn a_running_fetch_cancelled_says_nothing() {
    let fake = FakeTransport::held();
    fake.hold_thumbnails();
    let mut transfers = Transfers::new(Arc::new(fake.clone()));
    let hold = SessionHold::new();
    start(
        &mut transfers,
        fetch_order(7, FetchPart::Thumbnail, 0),
        &hold,
    );
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert_eq!(fake.attempts(), 1, "under way");
    transfers.cancel_fetch(ServerId(1), file(7), FetchPart::Thumbnail);
    assert!(!transfers.active());
    fake.release(1);
    let outcome = tokio::time::timeout(Duration::from_millis(100), transfers.next()).await;
    assert!(outcome.is_err(), "{outcome:?}");
}

/// A fetch finished, its outcome not yet read, then cancelled and asked
/// again: the late outcome of the first is dropped, and does not end the
/// second, still running.
#[tokio::test]
async fn a_late_outcome_does_not_end_the_next_fetch_of_the_same_file() {
    let fake = FakeTransport::held();
    fake.serve(b"first");
    let mut transfers = Transfers::new(Arc::new(fake.clone()));
    let hold = SessionHold::new();
    start(
        &mut transfers,
        fetch_order(7, FetchPart::Thumbnail, 0),
        &hold,
    );
    tokio::time::sleep(Duration::from_millis(50)).await;
    transfers.cancel_fetch(ServerId(1), file(7), FetchPart::Thumbnail);
    fake.hold_thumbnails();
    fake.serve(b"second");
    start(
        &mut transfers,
        fetch_order(7, FetchPart::Thumbnail, 0),
        &hold,
    );
    let outcome = tokio::time::timeout(Duration::from_millis(100), transfers.next()).await;
    assert!(outcome.is_err(), "the first one's outcome: {outcome:?}");
    assert!(transfers.active(), "the second one still runs");
    fake.release(1);
    let event = next(&mut transfers).await;
    let TransferEvent::Fetched { bytes, .. } = event else {
        panic!("{event:?}");
    };
    assert_eq!(&bytes[..], b"second");
    assert!(!transfers.active());
}
