//! "Show in folder" of a downloaded file (F269), in the model: offered on
//! the card once the file is written, it asks the engine to show the path
//! the client wrote, never one made from the received name.

use std::path::PathBuf;

use super::pictures::{file_id, thread};
use super::pins::{SERVER, chat};
use crate::app::command::Command;
use crate::app::intent::{FilesIntent, Intent};
use crate::app::model::transfers::TransferEvent;
use crate::files::transfer::Saved;

fn card_reveal(harness: &super::Harness) -> Option<String> {
    chat(harness)
        .messages
        .iter()
        .flat_map(|message| message.attachments.cards.clone())
        .next()
        .and_then(|card| card.reveal)
}

fn reveal(harness: &mut super::Harness) -> Vec<Command> {
    harness.intent(Intent::Files(FilesIntent::Reveal(file_id(3))))
}

/// F269: no arrow before the download or while it runs; once written,
/// the arrow shows the file at the path the client wrote.
#[test]
fn a_downloaded_file_is_shown_where_it_was_written() {
    let mut harness = thread();
    assert_eq!(card_reveal(&harness), None);
    assert!(reveal(&mut harness).is_empty());
    let folder = PathBuf::from("/tmp/chosen");
    harness.intent(Intent::Files(FilesIntent::SetDownloadFolder(Some(
        folder.clone(),
    ))));
    harness.intent(Intent::Files(FilesIntent::Download(file_id(3))));
    assert_eq!(card_reveal(&harness), None, "still running");
    assert!(reveal(&mut harness).is_empty());
    let written = folder.join("notes (1).pdf");
    let saved = Saved {
        name: "notes (1).pdf".to_owned(),
        path: written.clone(),
    };
    let done = TransferEvent::Downloaded {
        server: SERVER,
        file: file_id(3),
        saved,
    };
    harness.model.transfer_event(done, &harness.states);
    assert_eq!(
        card_reveal(&harness).as_deref(),
        Some("Afficher dans le dossier")
    );
    // The folder setting changed since: the written path still counts.
    harness.intent(Intent::Files(FilesIntent::SetDownloadFolder(None)));
    let commands = reveal(&mut harness);
    assert!(
        matches!(commands.as_slice(), [Command::Reveal(path)] if *path == written),
        "{commands:?}"
    );
}
