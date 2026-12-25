//! F300: profile pictures fetched into memory by the transfers of the
//! engine, by their identifier, never on all of the server's four places:
//! one stays free for the files and the GIFs, two when some wait.

use std::sync::Arc;

use disvoice_protocol::{AvatarId, ChannelId, FileId};
use hyper::StatusCode;

use super::super::transfers::{Order, Transfers};
use super::transfer_driver::{access, next};
use crate::app::model::transfers::TransferEvent;
use crate::app::model::transfers::pictures::{FetchOrder, FetchPart};
use crate::files::transfer::fake::{Answer, FakeTransport};
use crate::i18n::TransferWhy;
use crate::servers::ServerId;
use crate::servers::files::SessionHold;

const SERVER: ServerId = ServerId(1);

fn avatar(id: &str) -> AvatarId {
    AvatarId::new(id).unwrap_or_else(|error| panic!("{error}"))
}

fn thumbnail(file: u64) -> Order {
    Order::Fetch(FetchOrder {
        place: (
            SERVER,
            ChannelId::new(1).unwrap_or_else(|error| panic!("{error}")),
        ),
        picture: FileId::new(file)
            .unwrap_or_else(|error| panic!("{error}"))
            .into(),
        part: FetchPart::Thumbnail,
        size: 0,
    })
}

/// Starts what may start now; what was started, in order.
fn start_all(transfers: &mut Transfers, hold: &SessionHold) -> Vec<String> {
    let mut started = Vec::new();
    while let Some(order) = transfers.next_startable() {
        match order {
            Order::Photo(server, avatar) => {
                started.push(avatar.as_str().to_owned());
                transfers.start_photo_fetch((server, avatar), access(hold));
            }
            Order::Fetch(order) => {
                let file = order.picture.file().map_or(0, FileId::get);
                started.push(format!("file {file}"));
                transfers.start_fetch(order, access(hold));
            }
            other => panic!("unexpected order {other:?}"),
        }
    }
    started
}

#[tokio::test]
async fn a_picture_comes_into_memory_by_its_identifier() {
    let fake = FakeTransport::held();
    fake.serve(b"pixels");
    let mut transfers = Transfers::new(Arc::new(fake.clone()));
    let hold = SessionHold::new();
    transfers.queue(Order::Photo(SERVER, avatar("pa")));
    assert_eq!(start_all(&mut transfers, &hold), ["pa"]);
    let event = next(&mut transfers).await;
    let TransferEvent::PhotoFetched {
        avatar: got, bytes, ..
    } = event
    else {
        panic!("{event:?}");
    };
    assert_eq!((got, &bytes[..]), (avatar("pa"), &b"pixels"[..]));
    assert_eq!(fake.photos(), [avatar("pa")]);
    assert!(!transfers.active());
}

/// Three pictures at once per server, the fourth place free: a thumbnail
/// asked for meanwhile starts at once. A second one waits for a place,
/// which the pictures in the line do not take from it.
#[tokio::test]
async fn pictures_leave_a_place_to_what_is_asked_for_next() {
    let fake = FakeTransport::held();
    fake.serve(b"pixels");
    let mut transfers = Transfers::new(Arc::new(fake.clone()));
    let hold = SessionHold::new();
    for id in ["pa", "pb", "pc", "pd", "pe"] {
        transfers.queue(Order::Photo(SERVER, avatar(id)));
    }
    assert_eq!(start_all(&mut transfers, &hold), ["pa", "pb", "pc"]);
    transfers.queue(thumbnail(7));
    transfers.queue(thumbnail(8));
    assert_eq!(start_all(&mut transfers, &hold), ["file 7"]);
    next(&mut transfers).await;
    // Whatever ended: the thumbnail, not a picture queued long before it.
    assert_eq!(start_all(&mut transfers, &hold)[0], "file 8");
}

/// Two pictures at most at once per server while something else waits: a
/// third waits while a thumbnail starts, and goes once nothing else does.
#[tokio::test]
async fn two_pictures_at_most_at_once_beside_something_else() {
    let fake = FakeTransport::held();
    fake.serve(b"pixels");
    let mut transfers = Transfers::new(Arc::new(fake.clone()));
    let hold = SessionHold::new();
    for id in ["pa", "pb", "pc"] {
        transfers.queue(Order::Photo(SERVER, avatar(id)));
    }
    transfers.queue(thumbnail(7));
    transfers.queue(thumbnail(8));
    transfers.queue(thumbnail(9));
    let started = start_all(&mut transfers, &hold);
    assert_eq!(started, ["pa", "pb", "file 7", "file 8"]);
    transfers.cancel_fetch(SERVER, FileId::new(7).unwrap().into(), FetchPart::Thumbnail);
    assert_eq!(start_all(&mut transfers, &hold), ["file 9"]);
    transfers.cancel_fetch(SERVER, FileId::new(8).unwrap().into(), FetchPart::Thumbnail);
    assert_eq!(start_all(&mut transfers, &hold), ["pc"]);
}

/// A refused picture says why; one cancelled in the line never leaves.
#[tokio::test]
async fn a_refused_picture_says_why_and_a_cancelled_one_never_leaves() {
    let fake = FakeTransport::held();
    fake.answer(Answer::Refuse(StatusCode::NOT_FOUND));
    let mut transfers = Transfers::new(Arc::new(fake.clone()));
    let hold = SessionHold::new();
    for id in ["pa", "pb", "pc"] {
        transfers.queue(Order::Photo(SERVER, avatar(id)));
    }
    transfers.cancel_photo_fetch(SERVER, &avatar("pc"));
    assert_eq!(start_all(&mut transfers, &hold), ["pa", "pb"]);
    let event = next(&mut transfers).await;
    assert!(
        matches!(
            event,
            TransferEvent::PhotoFetchFailed {
                why: TransferWhy::Status(404),
                ..
            }
        ),
        "{event:?}"
    );
    next(&mut transfers).await;
    assert!(start_all(&mut transfers, &hold).is_empty());
    assert_eq!(fake.photos().len(), 2);
}
