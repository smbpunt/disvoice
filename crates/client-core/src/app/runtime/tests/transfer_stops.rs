//! F237, F243: what stops the transfers of the engine: a refused token, a
//! cancelled download.

use std::sync::Arc;
use std::time::Duration;

use disvoice_protocol::{FileId, Id};
use hyper::StatusCode;

use super::super::transfers::{Order, Transfers};
use super::transfer_driver::{WAIT, access, next, order, send_id, start, upload_id};
use crate::app::model::transfers::TransferEvent;
use crate::app::model::transfers::downloads::DownloadOrder;
use crate::files::transfer::fake::{Answer, FakeTransport};
use crate::i18n::TransferWhy;
use crate::servers::files::SessionHold;
use crate::servers::{PendingUpload, ServerId};

fn download_order(file: u64, folder: &std::path::Path) -> DownloadOrder {
    let file: FileId = Id::new(file).unwrap_or_else(|error| panic!("{error}"));
    DownloadOrder {
        server: ServerId(1),
        file,
        name: "notes.txt".to_owned(),
        folder: folder.to_owned(),
        size: 5,
        mode: crate::app::model::transfers::downloads::SaveMode::FreeName,
    }
}

fn start_download(transfers: &mut Transfers, order: DownloadOrder, hold: &SessionHold) {
    transfers.queue(Order::Download(order));
    let Some(Order::Download(order)) = transfers.next_startable() else {
        panic!("download not startable");
    };
    transfers.start_download(order, access(hold));
}

/// A `401`: every transfer of the session stops, and no request leaves
/// before the next session (five refused tokens block the address).
#[tokio::test]
async fn a_refused_token_stops_every_transfer_and_sends_nothing_more() {
    let fake = FakeTransport::held();
    fake.answer(Answer::Refuse(StatusCode::UNAUTHORIZED));
    let mut transfers = Transfers::new(Arc::new(fake.clone()));
    let hold = SessionHold::new();
    let send = send_id(&mut Default::default());
    for index in 0..2 {
        let (answer, pending) = PendingUpload::channel();
        start(
            &mut transfers,
            order(send, index, 10, false),
            Ok(pending),
            access(&hold),
        );
        let _ = answer.send(Ok(upload_id(5 + index as u64)));
        let _ = next(&mut transfers).await;
    }
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert_eq!(fake.attempts(), 2, "both uploads under way");
    fake.release(1);
    for _ in 0..2 {
        let event = next(&mut transfers).await;
        let TransferEvent::UploadFailed { why, .. } = event else {
            panic!("{event:?}");
        };
        assert_eq!(why, TransferWhy::Lost);
    }
    let folder = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
    start_download(&mut transfers, download_order(3, folder.path()), &hold);
    let event = next(&mut transfers).await;
    assert!(
        matches!(
            event,
            TransferEvent::DownloadFailed {
                why: TransferWhy::Lost,
                ..
            }
        ),
        "{event:?}"
    );
    assert_eq!(fake.attempts(), 2, "no request after the 401");
}

/// A cancelled download stops at once: no outcome, nothing left.
#[tokio::test]
async fn a_cancelled_download_stops_and_leaves_its_place() {
    let fake = FakeTransport::held();
    fake.serve(b"hello");
    let mut transfers = Transfers::new(Arc::new(fake));
    let hold = SessionHold::new();
    let folder = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
    let order = download_order(3, folder.path());
    let file = order.file;
    // A waiting one leaves the line.
    transfers.queue(Order::Download(order));
    transfers.cancel_download(ServerId(1), file);
    assert!(transfers.next_startable().is_none());
    // A running one is stopped.
    start_download(&mut transfers, download_order(3, folder.path()), &hold);
    transfers.cancel_download(ServerId(1), file);
    assert!(!transfers.active());
    let outcome = tokio::time::timeout(Duration::from_millis(200), transfers.next()).await;
    assert!(
        outcome.is_err(),
        "a cancelled download says nothing: {outcome:?}"
    );
}

/// "Cancel" that reaches a download already written (its outcome sent,
/// not yet read): the file is on the disk, so the outcome is still told
/// and the card says "Downloaded" rather than offering it again.
#[tokio::test]
async fn a_download_written_before_its_cancel_is_still_told() {
    let fake = FakeTransport::held();
    fake.serve(b"hello");
    let mut transfers = Transfers::new(Arc::new(fake));
    let hold = SessionHold::new();
    let folder = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
    let order = download_order(3, folder.path());
    let file = order.file;
    start_download(&mut transfers, order, &hold);
    // Waits for the outcome to be sent, not for a time: a download still
    // writing when "Cancel" reaches it is removed and says nothing.
    let deadline = tokio::time::Instant::now() + WAIT;
    while !transfers.told() {
        assert!(tokio::time::Instant::now() < deadline, "never written");
        tokio::time::sleep(Duration::from_millis(1)).await;
    }
    assert!(transfers.active(), "its outcome not read yet");
    transfers.cancel_download(ServerId(1), file);
    assert!(!transfers.active());
    let event = next(&mut transfers).await;
    let TransferEvent::Downloaded { saved, .. } = event else {
        panic!("{event:?}");
    };
    let written = std::fs::read(folder.path().join(&saved.name));
    assert_eq!(written.ok().as_deref(), Some(&b"hello"[..]));
}
