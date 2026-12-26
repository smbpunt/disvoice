//! A preview that no longer says what would leave (F256): the protocol
//! has no guard against a stale plan, so a preview grown old or outdated
//! by an event is asked again instead of confirmed, and a renewed preview
//! whose count changed cannot be confirmed by the same double click.

use std::time::Duration;

use disvoice_protocol::{
    Attachment, ChatMessage, CleanupTarget, ClientMessage, FileId, FileKind, FileName, FileRequest,
    FileSize, ServerMessage, TextContent,
};

use super::storage::{
    A, advance, applied_files, asked, files_target, panel, plan, read_tab, reply, show_files,
    storage,
};
use super::{DISCUSSION, Harness, ME, channel, message};
use crate::app::intent::{CleanupChoice, StorageIntent};
use crate::app::model::storage::StorageAsk;
use crate::app::panels::storage::{PREVIEW_FRESH_FOR, READ_HOLD};
use crate::servers::ServerEventKind;

fn with_file(id: u64) -> ChatMessage {
    let mut created = message(id, DISCUSSION, ME);
    let attachment = Attachment {
        id: FileId::new(id).unwrap(),
        name: FileName::new("gros.iso").unwrap(),
        size: FileSize::new(700).unwrap(),
        kind: FileKind::File,
    };
    created.content = TextContent::new(None, vec![attachment]).unwrap().into();
    created
}

/// "Confirm" asks the preview of `target` again: its number.
fn asked_again(harness: &mut Harness, target: CleanupTarget) -> u64 {
    let commands = harness.intent(storage(StorageIntent::Confirm));
    match asked(&commands) {
        Some((
            ClientMessage::Files(FileRequest::PlanCleanup { target: asked }),
            StorageAsk::Preview(n),
        )) if asked == target => n,
        other => panic!("preview asked again expected, got {other:?}"),
    }
}

/// A text message adds no file: the preview of the files stays good; a
/// new file outdates it, asked again then said to be recalculated.
#[test]
fn a_preview_outdated_by_a_new_file_is_asked_again() {
    let mut harness = read_tab();
    show_files(&mut harness, 3);
    harness.message(
        A,
        ServerMessage::MessageCreated {
            message: message(50, DISCUSSION, ME),
        },
    );
    applied_files(&harness.intent(storage(StorageIntent::Confirm)));

    let mut harness = read_tab();
    show_files(&mut harness, 3);
    harness.message(
        A,
        ServerMessage::MessageCreated {
            message: with_file(51),
        },
    );
    let again = asked_again(&mut harness, files_target());
    reply(
        &mut harness,
        StorageAsk::Preview(again),
        plan(files_target(), 3),
    );
    assert!(
        panel(&harness)
            .removal
            .unwrap()
            .text
            .ends_with("Aperçu recalculé : vérifiez avant de confirmer.")
    );
}

/// Emptying a channel is outdated by any new message of it; any preview
/// by a resynchronization.
#[test]
fn a_new_message_or_a_resync_outdates_a_preview() {
    let mut harness = read_tab();
    let channel_id = channel(DISCUSSION);
    let Some((_, StorageAsk::Preview(n))) = asked(&harness.intent(storage(StorageIntent::Plan(
        CleanupChoice::ChannelMessages(channel_id),
    )))) else {
        panic!("preview expected");
    };
    let target = CleanupTarget::ChannelMessages { channel_id };
    reply(&mut harness, StorageAsk::Preview(n), plan(target, 0));
    harness.message(
        A,
        ServerMessage::MessageCreated {
            message: message(50, DISCUSSION, ME),
        },
    );
    asked_again(&mut harness, target);

    let mut harness = read_tab();
    show_files(&mut harness, 3);
    harness.event(A, ServerEventKind::Synchronized);
    asked_again(&mut harness, files_target());
}

/// A preview shown 30 seconds ago is asked again too.
#[test]
fn a_preview_grown_old_is_asked_again() {
    let mut harness = read_tab();
    show_files(&mut harness, 3);
    advance(&mut harness, PREVIEW_FRESH_FOR - Duration::from_millis(1));
    applied_files(&harness.intent(storage(StorageIntent::Confirm)));

    let mut harness = read_tab();
    show_files(&mut harness, 3);
    advance(&mut harness, PREVIEW_FRESH_FOR);
    asked_again(&mut harness, files_target());
}

/// A double click on "Confirm" of a stale preview: the first click asks
/// it again; if the count changed, the second, right after the new
/// preview, sends nothing; once it could be read, it is taken. If the
/// count did not change, the second click is taken at once.
#[test]
fn a_renewed_preview_is_not_confirmed_by_a_double_click() {
    let mut harness = read_tab();
    show_files(&mut harness, 3);
    advance(&mut harness, PREVIEW_FRESH_FOR);
    let again = asked_again(&mut harness, files_target());
    reply(
        &mut harness,
        StorageAsk::Preview(again),
        plan(files_target(), 40),
    );
    assert!(harness.intent(storage(StorageIntent::Confirm)).is_empty());
    advance(&mut harness, READ_HOLD);
    applied_files(&harness.intent(storage(StorageIntent::Confirm)));

    let mut harness = read_tab();
    show_files(&mut harness, 3);
    advance(&mut harness, PREVIEW_FRESH_FOR);
    let again = asked_again(&mut harness, files_target());
    reply(
        &mut harness,
        StorageAsk::Preview(again),
        plan(files_target(), 3),
    );
    applied_files(&harness.intent(storage(StorageIntent::Confirm)));
}
