//! F237, F243: the transfers of the engine, on the test transport.

use std::sync::Arc;
use std::time::Duration;

use disvoice_protocol::{
    ChannelId, ErrorCode, FileId, FileName, FileSize, FileToken, Id, MaxFileSize, UploadContent,
    UploadSpec, UploadTarget,
};
use hyper::StatusCode;

use super::super::transfers::{Order, Transfers};
use crate::address::ServerAddress;
use crate::app::model::transfers::downloads::DownloadOrder;
use crate::app::model::transfers::outbox::SendId;
use crate::app::model::transfers::sending::UploadOrder;
use crate::app::model::transfers::{TransferEvent, TransferKey};
use crate::files::transfer::fake::{Answer, FakeTransport};
use crate::files::transfer::{Content, UploadPart};
use crate::fingerprint::Fingerprint;
use crate::i18n::TransferWhy;
use crate::servers::files::SessionHold;
use crate::servers::{FileAccess, PendingUpload, RequestError, ServerId};

pub(super) const WAIT: Duration = Duration::from_secs(5);

pub(super) fn access(hold: &SessionHold) -> Option<FileAccess> {
    Some(FileAccess {
        address: ServerAddress::new("127.0.0.1", 9).unwrap_or_else(|error| panic!("{error}")),
        fingerprint: Fingerprint::of_certificate(b"test"),
        token: FileToken::from_bytes([7; 32]),
        life: hold.life(),
    })
}

pub(super) fn send_id(
    transfers_outbox: &mut crate::app::model::transfers::outbox::Outbox,
) -> SendId {
    let channel = ChannelId::new(1).unwrap_or_else(|error| panic!("{error}"));
    transfers_outbox.start((ServerId(1), channel), None, None, Vec::new())
}

pub(super) fn order(send: SendId, index: usize, bytes: usize, thumbnail: bool) -> UploadOrder {
    let channel_id = ChannelId::new(1).unwrap_or_else(|error| panic!("{error}"));
    let size = FileSize::new(bytes as u64).unwrap_or_else(|error| panic!("{error}"));
    UploadOrder {
        server: ServerId(1),
        send,
        index,
        target: UploadTarget::Channel { channel_id },
        spec: UploadSpec {
            name: FileName::new("notes.pdf").unwrap_or_else(|error| panic!("{error}")),
            size,
            content: UploadContent::File,
        },
        content: Content::Memory(vec![1; bytes].into()),
        thumbnail: thumbnail.then(|| Arc::from(vec![2; 10])),
    }
}

pub(super) fn upload_id(value: u64) -> disvoice_protocol::UploadId {
    Id::new(value).unwrap_or_else(|error| panic!("{error}"))
}

/// Puts an upload in line and starts it, with its `begin_upload` answer.
pub(super) fn start(
    transfers: &mut Transfers,
    order: UploadOrder,
    begun: Result<PendingUpload, RequestError>,
    access: Option<FileAccess>,
) {
    transfers.queue(Order::Upload(order));
    let Some(Order::Upload(order)) = transfers.next_startable() else {
        panic!("upload not startable");
    };
    transfers.start_upload(order, begun, access);
}

pub(super) async fn next(transfers: &mut Transfers) -> TransferEvent {
    tokio::time::timeout(WAIT, transfers.next())
        .await
        .unwrap_or_else(|_| panic!("no transfer event"))
        .unwrap_or_else(|| panic!("transfers closed"))
}

#[tokio::test]
async fn an_upload_is_granted_sent_then_its_thumbnail() {
    let fake = FakeTransport::held();
    let mut transfers = Transfers::new(Arc::new(fake.clone()));
    let hold = SessionHold::new();
    let send = send_id(&mut Default::default());
    let (answer, pending) = PendingUpload::channel();
    start(
        &mut transfers,
        order(send, 0, 1000, true),
        Ok(pending),
        access(&hold),
    );
    assert!(transfers.active());
    let _ = answer.send(Ok(upload_id(5)));
    let begun = next(&mut transfers).await;
    assert!(matches!(begun, TransferEvent::Begun { index: 0, .. }));
    // Half sent, held by the transport: the bar shows it.
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert_eq!(transfers.moved(), vec![(TransferKey::Upload(send, 0), 500)]);
    fake.release(2);
    assert_eq!(
        next(&mut transfers).await,
        TransferEvent::Sent { send, index: 0 }
    );
    assert!(!transfers.active());
    let parts: Vec<_> = fake.uploads();
    assert_eq!(
        parts,
        vec![
            (UploadPart::File(upload_id(5)), 1000),
            (UploadPart::Thumbnail(upload_id(5)), 10)
        ]
    );
}

#[tokio::test]
async fn a_refused_begin_upload_says_its_reason() {
    let mut transfers = Transfers::new(Arc::new(FakeTransport::held()));
    let hold = SessionHold::new();
    let send = send_id(&mut Default::default());
    let (answer, pending) = PendingUpload::channel();
    start(
        &mut transfers,
        order(send, 0, 10, false),
        Ok(pending),
        access(&hold),
    );
    let refusal = ErrorCode::FileTooLarge {
        max_bytes: MaxFileSize::new(10 * 1024 * 1024).unwrap_or_else(|error| panic!("{error}")),
    };
    let _ = answer.send(Err(RequestError::Rejected(refusal.clone())));
    let event = next(&mut transfers).await;
    let why = TransferWhy::Refused(refusal);
    assert_eq!(
        event,
        TransferEvent::UploadFailed {
            send,
            index: 0,
            why
        }
    );
}

#[tokio::test]
async fn a_refused_put_and_a_lost_token_fail_without_retry() {
    let fake = FakeTransport::held();
    fake.answer(Answer::Refuse(StatusCode::PAYLOAD_TOO_LARGE));
    fake.release(1);
    let mut transfers = Transfers::new(Arc::new(fake.clone()));
    let hold = SessionHold::new();
    let send = send_id(&mut Default::default());
    let (answer, pending) = PendingUpload::channel();
    start(
        &mut transfers,
        order(send, 0, 10, false),
        Ok(pending),
        access(&hold),
    );
    let _ = answer.send(Ok(upload_id(5)));
    let _ = next(&mut transfers).await;
    let why = TransferWhy::Status(413);
    assert_eq!(
        next(&mut transfers).await,
        TransferEvent::UploadFailed {
            send,
            index: 0,
            why
        }
    );
    // A 401: the session is over, said as a lost connection.
    fake.answer(Answer::Refuse(StatusCode::UNAUTHORIZED));
    fake.release(1);
    let (answer, pending) = PendingUpload::channel();
    start(
        &mut transfers,
        order(send, 1, 10, false),
        Ok(pending),
        access(&hold),
    );
    let _ = answer.send(Ok(upload_id(6)));
    let _ = next(&mut transfers).await;
    let why = TransferWhy::Lost;
    assert_eq!(
        next(&mut transfers).await,
        TransferEvent::UploadFailed {
            send,
            index: 1,
            why
        }
    );
    assert!(fake.uploads().is_empty());
}

#[tokio::test]
async fn the_end_of_the_session_stops_the_upload_at_once() {
    let fake = FakeTransport::held();
    let mut transfers = Transfers::new(Arc::new(fake.clone()));
    let hold = SessionHold::new();
    let send = send_id(&mut Default::default());
    let (answer, pending) = PendingUpload::channel();
    start(
        &mut transfers,
        order(send, 0, 10, false),
        Ok(pending),
        access(&hold),
    );
    let _ = answer.send(Ok(upload_id(5)));
    let _ = next(&mut transfers).await;
    drop(hold);
    let why = TransferWhy::Lost;
    assert_eq!(
        next(&mut transfers).await,
        TransferEvent::UploadFailed {
            send,
            index: 0,
            why
        }
    );
    // Never sent, even once the transport would let it go.
    fake.release(1);
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert!(fake.uploads().is_empty());
}

#[tokio::test]
async fn without_a_session_nothing_is_sent() {
    let fake = FakeTransport::held();
    let mut transfers = Transfers::new(Arc::new(fake.clone()));
    let send = send_id(&mut Default::default());
    let (answer, pending) = PendingUpload::channel();
    start(&mut transfers, order(send, 0, 10, false), Ok(pending), None);
    let _ = answer.send(Err(RequestError::NotConnected));
    let why = TransferWhy::Lost;
    assert_eq!(
        next(&mut transfers).await,
        TransferEvent::UploadFailed {
            send,
            index: 0,
            why
        }
    );
}

#[tokio::test]
async fn cancel_stops_the_uploads_of_its_send_only() {
    let fake = FakeTransport::held();
    let mut transfers = Transfers::new(Arc::new(fake.clone()));
    let hold = SessionHold::new();
    let mut outbox = Default::default();
    let (first, second) = (send_id(&mut outbox), send_id(&mut outbox));
    let (answer_a, pending_a) = PendingUpload::channel();
    let (answer_b, pending_b) = PendingUpload::channel();
    start(
        &mut transfers,
        order(first, 0, 10, false),
        Ok(pending_a),
        access(&hold),
    );
    start(
        &mut transfers,
        order(second, 0, 10, false),
        Ok(pending_b),
        access(&hold),
    );
    let _ = answer_a.send(Ok(upload_id(5)));
    let _ = answer_b.send(Ok(upload_id(6)));
    let _ = next(&mut transfers).await;
    let _ = next(&mut transfers).await;
    transfers.cancel(first);
    let why = TransferWhy::Lost;
    let stopped = TransferEvent::UploadFailed {
        send: first,
        index: 0,
        why,
    };
    assert_eq!(next(&mut transfers).await, stopped);
    fake.release(2);
    let done = TransferEvent::Sent {
        send: second,
        index: 0,
    };
    assert_eq!(next(&mut transfers).await, done);
    assert_eq!(fake.uploads(), vec![(UploadPart::File(upload_id(6)), 10)]);
    assert!(!transfers.active());
}

/// A grant arriving after "Cancel" still reaches the model, which cancels
/// it on the server; nothing is sent.
#[tokio::test]
async fn a_grant_after_cancel_is_reported_then_stops() {
    let fake = FakeTransport::held();
    let mut transfers = Transfers::new(Arc::new(fake.clone()));
    let hold = SessionHold::new();
    let send = send_id(&mut Default::default());
    let (answer, pending) = PendingUpload::channel();
    start(
        &mut transfers,
        order(send, 0, 10, false),
        Ok(pending),
        access(&hold),
    );
    transfers.cancel(send);
    let _ = answer.send(Ok(upload_id(5)));
    assert!(matches!(
        next(&mut transfers).await,
        TransferEvent::Begun { .. }
    ));
    let why = TransferWhy::Lost;
    let stopped = TransferEvent::UploadFailed {
        send,
        index: 0,
        why,
    };
    assert_eq!(next(&mut transfers).await, stopped);
    fake.release(1);
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert!(fake.uploads().is_empty());
}

/// Four transfers of a server at once; the fifth waits in line, its
/// `begin_upload` not sent, until a place is free.
#[tokio::test]
async fn at_most_four_files_of_a_server_move_at_once() {
    let fake = FakeTransport::held();
    let mut transfers = Transfers::new(Arc::new(fake.clone()));
    let hold = SessionHold::new();
    let send = send_id(&mut Default::default());
    for index in 0..5 {
        transfers.queue(Order::Upload(order(send, index, 10, false)));
    }
    let mut answers = Vec::new();
    while let Some(Order::Upload(order)) = transfers.next_startable() {
        let (answer, pending) = PendingUpload::channel();
        transfers.start_upload(order, Ok(pending), access(&hold));
        answers.push(answer);
    }
    assert_eq!(answers.len(), 4);
    for (index, answer) in answers.into_iter().enumerate() {
        let _ = answer.send(Ok(upload_id(index as u64 + 1)));
        let _ = next(&mut transfers).await;
    }
    fake.release(1);
    assert!(matches!(
        next(&mut transfers).await,
        TransferEvent::Sent { .. }
    ));
    assert!(matches!(transfers.next_startable(), Some(Order::Upload(_))));
    assert!(transfers.next_startable().is_none());
}

#[tokio::test]
async fn a_download_is_written_in_its_folder() {
    let fake = FakeTransport::held();
    fake.serve(b"hello");
    let mut transfers = Transfers::new(Arc::new(fake));
    let hold = SessionHold::new();
    let folder = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
    let file: FileId = Id::new(3).unwrap_or_else(|error| panic!("{error}"));
    let order = DownloadOrder {
        server: ServerId(1),
        file,
        name: "notes.txt".to_owned(),
        folder: folder.path().to_owned(),
        size: 5,
        mode: crate::app::model::transfers::downloads::SaveMode::FreeName,
    };
    transfers.queue(Order::Download(order));
    let Some(Order::Download(order)) = transfers.next_startable() else {
        panic!("download not startable");
    };
    transfers.start_download(order, access(&hold));
    let event = next(&mut transfers).await;
    let TransferEvent::Downloaded { saved, .. } = event else {
        panic!("not downloaded: {event:?}");
    };
    assert_eq!(saved.name, "notes.txt");
    let written = std::fs::read(folder.path().join("notes.txt"));
    assert_eq!(written.ok(), Some(b"hello".to_vec()));
}
