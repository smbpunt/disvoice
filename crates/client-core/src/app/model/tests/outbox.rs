//! F237: stages of a send with files.

use disvoice_protocol::{ChannelId, FileName, Id};

use disvoice_protocol::UploadId;

use crate::app::model::attach::Place;
use crate::app::model::transfers::outbox::{Outbox, SendStage};
use crate::servers::ServerId;
use crate::state::draft_files::DraftFile;
use crate::state::draft_files::{DraftFileId, DraftFileStatus};

fn place() -> Place {
    let channel = ChannelId::new(1).unwrap_or_else(|error| panic!("{error}"));
    (ServerId(1), channel)
}

fn upload(value: u64) -> UploadId {
    Id::new(value).unwrap_or_else(|error| panic!("{error}"))
}

fn files(count: usize) -> Vec<DraftFile> {
    (0..count)
        .map(|index| DraftFile {
            id: DraftFileId::default(),
            name: FileName::new(format!("{index}.pdf")).unwrap_or_else(|error| panic!("{error}")),
            status: DraftFileStatus::Preparing(None),
        })
        .collect()
}

#[test]
fn the_message_is_posted_once_every_file_is_sent_in_order() {
    let mut outbox = Outbox::default();
    let send = outbox.start(place(), None, None, files(2));
    assert!(outbox.begun(send, 1, upload(20)));
    assert!(outbox.begun(send, 0, upload(10)));
    outbox.progressed(send, 0, 512);
    assert_eq!(outbox.sent(send, 1), None);
    assert_eq!(outbox.sent(send, 0), Some(vec![upload(10), upload(20)]));
    let posting = outbox.all().iter().find(|one| one.id == send);
    assert_eq!(posting.map(|one| one.stage), Some(SendStage::Posting));
}

#[test]
fn cancel_gives_back_the_send_and_its_granted_uploads() {
    let mut outbox = Outbox::default();
    let send = outbox.start(place(), None, None, files(2));
    assert!(outbox.begun(send, 0, upload(10)));
    let cancelled = outbox
        .cancel(send)
        .unwrap_or_else(|| panic!("not cancelled"));
    assert_eq!(cancelled.uploads(), vec![upload(10)]);
    assert_eq!(cancelled.files.len(), 2);
    // An upload granted afterwards is no longer wanted.
    assert!(!outbox.begun(send, 1, upload(11)));
    assert_eq!(outbox.of(place()).count(), 0);
}

#[test]
fn a_send_being_posted_can_no_longer_be_cancelled() {
    let mut outbox = Outbox::default();
    let send = outbox.start(place(), None, None, files(1));
    assert!(outbox.begun(send, 0, upload(10)));
    assert!(outbox.sent(send, 0).is_some());
    assert!(outbox.cancel(send).is_none());
    assert!(outbox.take(send).is_some());
}
