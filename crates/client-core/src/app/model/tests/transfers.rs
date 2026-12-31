//! Sending files (F236 to F238) and downloading them (F243), in the
//! model: "Attach" where I may send, the send's steps, the draft given
//! back, removing a file while editing, the "Files" setting of a channel.

use std::path::PathBuf;

use crate::state::Role;
use disvoice_protocol::{
    Attachment, ClientMessage, ErrorCode, FileId, FileKind, FileName, FilePolicy, FileRequest,
    FileSize, MessageBody, ServerMessage, TextContent, UploadId,
};

use super::attach::{attach, files, notice, prepared, requests, set_files};
use super::pins::{SERVER, chat, opened};
use super::{ANNONCES, Harness, ME, channel, message, message_id};
use crate::app::command::{Command, Purpose};
use crate::app::intent::{
    AdminChannelIntent, AdminIntent, Field, FilesIntent, Intent, ReplyIntent,
};
use crate::app::model::transfers::TransferEvent;
use crate::app::view::ComposerFilesView;
use crate::i18n::TransferWhy;
use crate::servers::RequestError;

fn composer(harness: &Harness) -> ComposerFilesView {
    chat(harness).composer.files
}

fn upload(value: u64) -> UploadId {
    UploadId::new(value).unwrap_or_else(|error| panic!("{error}"))
}

fn file_id(value: u64) -> FileId {
    FileId::new(value).unwrap_or_else(|error| panic!("{error}"))
}

/// A ready file `name` in the draft of "annonces", and "voici" typed.
fn ready_draft(harness: &mut Harness, names: &[&str]) {
    let asked = requests(&harness.intent(attach(names)));
    for request in &asked {
        prepared(harness, request, 1000);
    }
    harness.intent(Intent::Edit(Field::Composer, "voici".into()));
}

fn uploads(commands: &[Command]) -> Vec<(usize, String)> {
    commands
        .iter()
        .filter_map(|command| match command {
            Command::Upload(order) => Some((order.index, order.spec.name.to_string())),
            _ => None,
        })
        .collect()
}

fn send_of(commands: &[Command]) -> crate::app::intent::SendId {
    commands
        .iter()
        .find_map(|command| match command {
            Command::Upload(order) => Some(order.send),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no upload in {commands:?}"))
}

/// File cards of the displayed thread (F243).
fn cards(harness: &Harness) -> Vec<crate::app::view::MessageFileView> {
    chat(harness)
        .messages
        .iter()
        .flat_map(|message| message.attachments.cards.clone())
        .collect()
}

fn event(harness: &mut Harness, event: TransferEvent) -> Vec<Command> {
    harness.model.transfer_event(event, &harness.states)
}

#[test]
fn attach_is_offered_only_where_i_may_send_files() {
    let mut harness = opened(Role::Member);
    assert_eq!(composer(&harness).attach.as_deref(), Some("Joindre"));
    set_files(&mut harness, FilePolicy::Admins);
    assert_eq!(composer(&harness).attach, None);
    set_files(&mut harness, FilePolicy::Nobody);
    assert_eq!(composer(&harness).attach, None);
    let mut admin = opened(Role::Admin);
    set_files(&mut admin, FilePolicy::Admins);
    assert_eq!(composer(&admin).attach.as_deref(), Some("Joindre"));
    // Not while editing a message.
    let mine = message(201, ANNONCES, ME);
    admin.message(SERVER, ServerMessage::MessageCreated { message: mine });
    admin.intent(Intent::StartEdit(message_id(201)));
    assert_eq!(composer(&admin).attach, None);
}

#[test]
fn enter_sends_the_files_then_posts_the_message_with_them() {
    let mut harness = opened(Role::Member);
    ready_draft(&mut harness, &["/a.pdf", "/b.pdf"]);
    let commands = harness.intent(Intent::SendDraft);
    assert_eq!(
        uploads(&commands),
        [(0, "a.pdf".to_owned()), (1, "b.pdf".to_owned())]
    );
    let send = send_of(&commands);
    // The composer is free at once; the send shows its files waiting.
    assert!(files(&harness).is_empty());
    assert_eq!(chat(&harness).composer.draft.text, "");
    let shown = composer(&harness).sending;
    assert_eq!(shown.len(), 1);
    assert_eq!(shown[0].files[0].detail, "En attente…");
    assert_eq!(shown[0].cancel.as_deref(), Some("Annuler"));

    for (index, id) in [(1, 20), (0, 10)] {
        let begun = TransferEvent::Begun {
            server: SERVER,
            send,
            index,
            upload: upload(id),
        };
        assert!(event(&mut harness, begun).is_empty());
    }
    harness.model.transfers_progressed(&[(
        crate::app::model::transfers::TransferKey::Upload(send, 0),
        500,
    )]);
    assert_eq!(composer(&harness).sending[0].files[0].permille, 500);
    assert!(event(&mut harness, TransferEvent::Sent { send, index: 1 }).is_empty());
    let posted = event(&mut harness, TransferEvent::Sent { send, index: 0 });
    let Some(Command::Request {
        message: ClientMessage::SendMessage { content, .. },
        purpose: Purpose::SendFiles(posting),
        ..
    }) = posted.first()
    else {
        panic!("message expected: {posted:?}");
    };
    assert_eq!(*posting, send);
    assert_eq!(content.body().map(MessageBody::as_str), Some("voici"));
    assert_eq!(content.attachments().as_slice(), [upload(10), upload(20)]);
    assert_eq!(composer(&harness).sending[0].cancel, None, "too late");
    harness
        .model
        .request_answered(SERVER, Purpose::SendFiles(send), Ok(()), &harness.states);
    assert!(composer(&harness).sending.is_empty());
}

#[test]
fn a_failed_send_gives_back_its_text_and_files_and_cancels_its_uploads() {
    let mut harness = opened(Role::Member);
    ready_draft(&mut harness, &["/a.pdf", "/b.pdf"]);
    let send = send_of(&harness.intent(Intent::SendDraft));
    let begun = TransferEvent::Begun {
        server: SERVER,
        send,
        index: 0,
        upload: upload(10),
    };
    event(&mut harness, begun);
    harness.intent(Intent::Edit(Field::Composer, "suivant".into()));
    let why = TransferWhy::Refused(ErrorCode::FilesNotAllowed);
    let stops = event(
        &mut harness,
        TransferEvent::UploadFailed {
            send,
            index: 1,
            why,
        },
    );
    assert!(matches!(
        stops.as_slice(),
        [Command::CancelUploads { server: SERVER, send: stopped, uploads }]
            if *stopped == send && *uploads == [upload(10)]
    ));
    assert_eq!(
        notice(&harness).as_deref(),
        Some(
            "« b.pdf » n'est pas parti : Ce canal n'accepte pas les fichiers. \
             Le message est revenu dans la saisie."
        )
    );
    let names: Vec<_> = files(&harness).into_iter().map(|file| file.name).collect();
    assert_eq!(names, ["a.pdf", "b.pdf"]);
    // A draft typed meanwhile is kept, after the text given back.
    assert_eq!(chat(&harness).composer.draft.text, "voici\nsuivant");
    assert!(composer(&harness).sending.is_empty());
}

/// A send replying to a message fails during an edit: its strip comes
/// back once the edit ends.
#[test]
fn a_failed_reply_gets_its_strip_back_after_an_edit() {
    let mut harness = opened(Role::Member);
    harness.message(
        SERVER,
        ServerMessage::MessageCreated {
            message: message(201, ANNONCES, ME),
        },
    );
    harness.message(
        SERVER,
        ServerMessage::MessageCreated {
            message: message(202, ANNONCES, ME),
        },
    );
    harness.intent(Intent::Reply(ReplyIntent::Start(message_id(201))));
    ready_draft(&mut harness, &["/a.pdf"]);
    let send = send_of(&harness.intent(Intent::SendDraft));
    assert!(chat(&harness).composer.reply.is_none());
    harness.intent(Intent::StartEdit(message_id(202)));
    let why = TransferWhy::Network;
    event(
        &mut harness,
        TransferEvent::UploadFailed {
            send,
            index: 0,
            why,
        },
    );
    assert!(
        chat(&harness).composer.reply.is_none(),
        "hidden during the edit"
    );
    harness.intent(Intent::Cancel);
    assert!(chat(&harness).composer.reply.is_some());
    assert_eq!(chat(&harness).composer.draft.text, "voici");
}

#[test]
fn cancel_gives_the_draft_back_and_a_late_grant_is_cancelled() {
    let mut harness = opened(Role::Member);
    ready_draft(&mut harness, &["/a.pdf"]);
    let send = send_of(&harness.intent(Intent::SendDraft));
    let stops = harness.intent(Intent::Files(FilesIntent::CancelSend(send)));
    assert!(
        matches!(stops.as_slice(), [Command::CancelUploads { uploads, .. }] if uploads.is_empty())
    );
    assert_eq!(chat(&harness).composer.draft.text, "voici");
    assert_eq!(files(&harness).len(), 1);
    let late = TransferEvent::Begun {
        server: SERVER,
        send,
        index: 0,
        upload: upload(10),
    };
    let cancelled = event(&mut harness, late);
    assert!(matches!(
        cancelled.as_slice(),
        [Command::Request {
            message: ClientMessage::Files(FileRequest::CancelUpload { .. }),
            ..
        }]
    ));
}

#[test]
fn a_file_still_being_prepared_holds_the_send() {
    let mut harness = opened(Role::Member);
    requests(&harness.intent(attach(&["/a.pdf"])));
    harness.intent(Intent::Edit(Field::Composer, "voici".into()));
    assert!(uploads(&harness.intent(Intent::SendDraft)).is_empty());
    assert_eq!(
        notice(&harness).as_deref(),
        Some("Un fichier est encore en préparation.")
    );
    assert_eq!(chat(&harness).composer.draft.text, "voici");
}

fn with_file(id: u64, text: Option<&str>) -> disvoice_protocol::ChatMessage {
    let attachment = Attachment {
        id: file_id(id),
        name: FileName::new("notes.pdf").unwrap_or_else(|error| panic!("{error}")),
        size: FileSize::new(2048).unwrap_or_else(|error| panic!("{error}")),
        kind: FileKind::File,
    };
    let body = text.map(|text| MessageBody::new(text).unwrap_or_else(|error| panic!("{error}")));
    let mut mine = message(id, ANNONCES, ME);
    mine.content = TextContent::new(body, vec![attachment])
        .unwrap_or_else(|error| panic!("{error}"))
        .into();
    mine
}

#[test]
fn a_file_is_removed_by_editing_and_the_last_one_refusal_is_said() {
    let mut harness = opened(Role::Member);
    let mine = with_file(201, None);
    harness.message(SERVER, ServerMessage::MessageCreated { message: mine });
    harness.intent(Intent::StartEdit(message_id(201)));
    let editing = composer(&harness).editing;
    assert_eq!(editing.len(), 1);
    assert_eq!(editing[0].name, "notes.pdf (2 Ko)");
    harness.intent(Intent::Files(FilesIntent::RemoveFromMessage(file_id(201))));
    assert!(composer(&harness).editing.is_empty());
    let commands = harness.intent(Intent::SendDraft);
    let Some(Command::Request {
        message:
            ClientMessage::EditMessage {
                message_id: edited,
                body,
                remove_attachments,
            },
        purpose: Purpose::RemoveFiles { last: true },
        ..
    }) = commands.first()
    else {
        panic!("edit expected: {commands:?}");
    };
    assert_eq!((*edited, body.clone()), (message_id(201), None));
    assert_eq!(remove_attachments.as_slice(), [file_id(201)]);
    let refused = RequestError::Rejected(ErrorCode::InvalidState);
    let purpose = Purpose::RemoveFiles { last: true };
    harness
        .model
        .request_answered(SERVER, purpose, Err(refused.clone()), &harness.states);
    assert_eq!(
        notice(&harness).as_deref(),
        Some(
            "On ne peut pas retirer le dernier fichier d'un message sans texte : \
             écrivez un texte ou supprimez le message."
        )
    );
    // Another cause of the same code is not said as the last file.
    let purpose = Purpose::RemoveFiles { last: false };
    harness
        .model
        .request_answered(SERVER, purpose, Err(refused), &harness.states);
    let said = notice(&harness).unwrap_or_default();
    assert!(!said.contains("dernier fichier"), "{said}");
}

#[test]
fn download_goes_to_the_chosen_folder_once_at_a_time() {
    let mut harness = opened(Role::Member);
    let mine = with_file(201, Some("pièce"));
    harness.message(SERVER, ServerMessage::MessageCreated { message: mine });
    let shown = cards(&harness);
    assert_eq!((shown.len(), shown[0].name.as_str()), (1, "notes.pdf"));
    let folder = PathBuf::from("/tmp/chosen");
    let saved = harness.intent(Intent::Files(FilesIntent::SetDownloadFolder(Some(
        folder.clone(),
    ))));
    assert!(
        matches!(saved.as_slice(), [Command::SaveInterface(prefs)] if prefs.download_dir == Some(folder.clone()))
    );
    let commands = harness.intent(Intent::Files(FilesIntent::Download(file_id(201))));
    let [Command::Download(order)] = commands.as_slice() else {
        panic!("download expected: {commands:?}");
    };
    assert_eq!(
        (order.folder.clone(), order.name.as_str(), order.size),
        (folder, "notes.pdf", 2048)
    );
    // Already running: not twice.
    assert!(
        harness
            .intent(Intent::Files(FilesIntent::Download(file_id(201))))
            .is_empty()
    );
    let download = cards(&harness)[0].download.clone();
    assert_eq!(
        download.map(|shown| shown.stage),
        Some(crate::app::view::DownloadStage::Running)
    );
    // Cancelled: stopped, "Download" offered again.
    let cancelled = harness.intent(Intent::Files(FilesIntent::CancelDownload(file_id(201))));
    assert!(matches!(
        cancelled.as_slice(),
        [Command::CancelDownload { server: SERVER, file }] if *file == file_id(201)
    ));
    assert_eq!(cards(&harness)[0].download, None);
    let again = harness.intent(Intent::Files(FilesIntent::Download(file_id(201))));
    assert_eq!(again.len(), 1);
    // A file of no loaded message: nothing.
    assert!(
        harness
            .intent(Intent::Files(FilesIntent::Download(file_id(999))))
            .is_empty()
    );
}

#[test]
fn the_files_setting_of_a_channel_goes_to_the_server() {
    let mut harness = opened(Role::Admin);
    harness.intent(Intent::Admin(AdminIntent::Open));
    let annonces = channel(ANNONCES);
    let action = AdminChannelIntent::SetChannelFiles(annonces, FilePolicy::Admins);
    let commands = harness.intent(Intent::Admin(AdminIntent::Channels(action)));
    assert!(matches!(
        commands.as_slice(),
        [Command::Request {
            server: SERVER,
            message: ClientMessage::Files(FileRequest::SetChannelFiles {
                channel_id,
                files: FilePolicy::Admins,
            }),
            purpose: Purpose::ChannelFiles,
        }] if *channel_id == annonces
    ));
}
