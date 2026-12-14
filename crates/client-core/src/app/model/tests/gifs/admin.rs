//! "GIF" tab of the admin menu (F251, F252): its list, rename, the state
//! of the library, and imports file by file (refusals, uploads cancelled
//! on the server, files the client could not prepare).

use disvoice_protocol::{
    ClientMessage, ErrorCode, FileRequest, GifLibraryState, RenameGif, Role, ServerMessage,
    UploadId,
};

use super::super::Harness;
use super::super::attach::{prepared, requests};
use super::super::pins::SERVER;
use super::{answer, asked, fetched, gif, gif_id};
use crate::app::command::{Command, GifRequest, Purpose};
use crate::app::intent::{AdminIntent, AdminTab, Field, GifIntent, Intent};
use crate::app::model::attach::{PrepareFailure, PreparedFile};
use crate::app::model::transfers::TransferEvent;
use crate::app::model::transfers::pictures::FetchPart;
use crate::app::view::{AdminGifsView, ModalView};
use crate::files::attach::LoadError;
use crate::files::picture::ImageRefusal;
use crate::i18n::TransferWhy;
use crate::servers::RequestError;

/// An admin on the "GIF" tab, the GIF "a" listed.
fn gif_admin() -> Harness {
    let mut harness = super::super::pins::opened(Role::Admin);
    harness.intent(Intent::Admin(AdminIntent::Open));
    let commands = harness.intent(Intent::Admin(AdminIntent::ShowTab(AdminTab::Gifs)));
    let pages = asked(&commands);
    assert_eq!(pages.len(), 1);
    let commands = answer(&mut harness, pages[0].0, vec![gif("a")], None);
    assert_eq!(fetched(&commands, FetchPart::Thumbnail), ["a"]);
    harness
}

fn tab(harness: &Harness) -> AdminGifsView {
    match harness.view().modal {
        Some(ModalView::Admin(admin)) => admin.gifs.expect("GIF tab"),
        other => panic!("admin menu expected: {other:?}"),
    }
}

/// Requests sent among the effects, with their purpose.
fn requests_sent(commands: &[Command]) -> Vec<(FileRequest, Purpose)> {
    commands
        .iter()
        .filter_map(|command| match command {
            Command::Request {
                message: ClientMessage::Files(request),
                purpose,
                ..
            } => Some((request.clone(), purpose.clone())),
            _ => None,
        })
        .collect()
}

fn upload(id: u64) -> UploadId {
    UploadId::new(id).unwrap()
}

/// F251: a name that cannot be a GIF's is said and sends nothing; a good
/// one is sent, and the list is asked again once accepted.
#[test]
fn rename_checks_the_name_then_reloads() {
    let mut harness = gif_admin();
    harness.intent(Intent::Gifs(GifIntent::StartRename(gif_id("a"))));
    assert_eq!(
        tab(&harness).rename.map(|field| field.text),
        Some("chat a".into())
    );
    for bad in ["   ", &"x".repeat(65)] {
        harness.intent(Intent::Edit(Field::GifName, bad.to_owned()));
        let commands = harness.intent(Intent::Gifs(GifIntent::ConfirmRename));
        assert!(requests_sent(&commands).is_empty());
        let error = tab(&harness).error.unwrap_or_default();
        assert!(error.starts_with("Un nom de GIF fait 1 à 64"), "{error}");
    }
    harness.intent(Intent::Edit(Field::GifName, "matou".into()));
    let commands = harness.intent(Intent::Gifs(GifIntent::ConfirmRename));
    let [(FileRequest::RenameGif(RenameGif { name, .. }), purpose)] = &requests_sent(&commands)[..]
    else {
        panic!("{commands:?}");
    };
    assert_eq!(name.as_str(), "matou");
    let commands = harness
        .model
        .request_answered(SERVER, purpose.clone(), Ok(()), &harness.states);
    assert_eq!(asked(&commands).len(), 1, "list asked again");
}

/// F252: the library disabled while the tab is open: the list leaves, the
/// tab keeps its switch and says what a disabled library still does. The
/// last refusal is forgotten when the menu closes.
#[test]
fn a_disabled_library_empties_the_admin_tab() {
    let mut harness = gif_admin();
    let refused = Err(RequestError::Rejected(ErrorCode::Forbidden));
    let purpose = Purpose::Gif(GifRequest::Remove);
    harness
        .model
        .request_answered(SERVER, purpose, refused, &harness.states);
    assert!(tab(&harness).error.is_some());
    let disabled = ServerMessage::GifLibraryChanged {
        state: GifLibraryState::Disabled,
    };
    harness.message(SERVER, disabled);
    let view = tab(&harness);
    assert!(view.list.is_none());
    assert!(view.hint.is_some());
    assert!(view.import.is_none());
    assert!(harness.model.files.gifs.browse.is_none());
    harness.intent(Intent::Cancel);
    assert!(harness.model.files.gifs.error.is_none());
}

/// F251: three files imported at once go each their own way: one the
/// client cannot prepare says why and sends nothing; one whose upload
/// fails after it began has it cancelled on the server; one refused by
/// `import_gif` too; none stops the others.
#[test]
fn each_imported_file_goes_its_own_way() {
    let mut harness = gif_admin();
    let paths = ["/g/grand.gif", "/g/coupe.gif", "/g/faux.gif"];
    let commands = harness.intent(Intent::Gifs(GifIntent::Import(
        paths.iter().map(Into::into).collect(),
    )));
    let asked_files = requests(&commands);
    assert_eq!(asked_files.len(), 3);
    let too_large = PreparedFile {
        target: asked_files[0].target,
        outcome: Err(PrepareFailure::Load(LoadError::Image(
            ImageRefusal::TooManyPixels,
        ))),
    };
    let commands = harness.model.file_prepared(too_large, &harness.states);
    assert!(commands.is_empty(), "nothing sent");
    assert_eq!(
        tab(&harness).imports[0],
        "grand.gif : non importé, image trop grande pour être préparée."
    );
    prepared(&mut harness, &asked_files[1], 2_048);
    prepared(&mut harness, &asked_files[2], 2_048);
    let send = |index: usize| match asked_files[index].target {
        crate::app::model::attach::PrepareFor::GifImport { batch, .. } => batch,
        other => panic!("{other:?}"),
    };
    let begun = |index: usize, id| TransferEvent::Begun {
        server: SERVER,
        send: send(index),
        index,
        upload: upload(id),
    };
    harness.model.transfer_event(begun(1, 11), &harness.states);
    harness.model.transfer_event(begun(2, 12), &harness.states);
    let failed = TransferEvent::UploadFailed {
        send: send(1),
        index: 1,
        why: TransferWhy::Lost,
    };
    let commands = harness.model.transfer_event(failed, &harness.states);
    let cancel = FileRequest::CancelUpload {
        upload_id: upload(11),
    };
    assert_eq!(requests_sent(&commands), [(cancel, Purpose::CancelUpload)]);
    refused_by_the_server(&mut harness, send(2));
    assert!(tab(&harness).clear_imports.is_some());
}

/// File 2 of import `send` (upload 12), sent whole, refused by
/// `import_gif`: its upload is cancelled, the line says why.
fn refused_by_the_server(
    harness: &mut Harness,
    send: crate::app::model::transfers::outbox::SendId,
) {
    let sent = TransferEvent::Sent { send, index: 2 };
    let commands = harness.model.transfer_event(sent, &harness.states);
    let [(FileRequest::ImportGif(import), purpose)] = &requests_sent(&commands)[..] else {
        panic!("{commands:?}");
    };
    assert_eq!(import.name.as_str(), "faux");
    let refused = Err(RequestError::Rejected(ErrorCode::NotAGif));
    let commands =
        harness
            .model
            .request_answered(SERVER, purpose.clone(), refused, &harness.states);
    let cancel = FileRequest::CancelUpload {
        upload_id: upload(12),
    };
    assert_eq!(requests_sent(&commands), [(cancel, Purpose::CancelUpload)]);
    assert!(asked(&commands).is_empty(), "nothing imported: no reload");
    let lines = tab(harness).imports;
    assert_eq!(lines[2], "faux.gif : non importé, ce n'est pas un GIF.");
}
