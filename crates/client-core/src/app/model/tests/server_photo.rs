//! The dialog « Photo du serveur » (F361, F362, F366, F377), without a
//! network: opened from the server menu by an admin, the chosen file
//! prepared by the preparation of the profile picture, previewed, then
//! sent; « Retirer la photo ? » before `remove_server_photo`. Helpers
//! shared by the tiles' tests.

use disvoice_protocol::{
    AvatarFormat, AvatarId, AvatarPixels, ClientMessage, DirectEvent, DirectRequest, ErrorCode,
    FeatureState, Role, ServerFeatures, ServerMessage, UploadContent, UploadId, UploadTarget,
};

use super::Harness;
use super::profile_photo::prepared;
use crate::app::command::{Command, Purpose};
use crate::app::intent::{Intent, ServerPhotoIntent};
use crate::app::model::server_photo::ServerPhotoStep;
use crate::app::model::transfers::TransferEvent;
use crate::app::view::{ModalView, ServerPhotoView};
use crate::i18n::TransferWhy;
use crate::profile::read_photo;
use crate::servers::{RequestError, ServerId};

pub(super) const UN: ServerId = ServerId(1);

pub(super) fn avatar(id: &str) -> AvatarId {
    AvatarId::new(id).unwrap()
}

/// The server "Un" says its picture: `id`, or none.
pub(super) fn photo_changed(harness: &mut Harness, id: Option<&str>) -> Vec<Command> {
    let photo = id.map(avatar);
    harness.message(
        UN,
        ServerMessage::Direct(DirectEvent::ServerPhotoChanged { photo }),
    )
}

/// The server "Un" turns its picture on or off (F366).
pub(super) fn photo_feature(harness: &mut Harness, state: FeatureState) -> Vec<Command> {
    let features = ServerFeatures {
        server_photo: state,
        ..ServerFeatures::default()
    };
    harness.message(
        UN,
        ServerMessage::Direct(DirectEvent::ServerFeaturesChanged { features }),
    )
}

fn act(action: ServerPhotoIntent) -> Intent {
    Intent::ServerPhoto(action)
}

/// The dialog on screen.
fn dialog(harness: &Harness) -> Option<ServerPhotoView> {
    match harness.view().modal {
        Some(ModalView::ServerPhoto(view)) => Some(*view),
        _ => None,
    }
}

/// "Un" connected, I am its admin, the dialog open, a file chosen: the
/// ticket of its preparation.
fn chosen(harness: &mut Harness) -> u64 {
    harness.connect(1, "Un", Role::Admin);
    harness.intent(act(ServerPhotoIntent::Open(UN)));
    assert!(dialog(harness).is_some());
    let path = std::path::PathBuf::from("/tmp/serveur.png");
    let commands = harness.intent(act(ServerPhotoIntent::Chosen(path.clone())));
    let [
        Command::PreparePhoto {
            ticket,
            path: asked,
        },
    ] = commands.as_slice()
    else {
        panic!("preparation expected: {commands:?}");
    };
    assert_eq!(*asked, path);
    *ticket
}

/// The requests of the dialog sent.
fn sent(commands: &[Command]) -> Vec<(DirectRequest, ServerPhotoStep)> {
    commands
        .iter()
        .filter_map(|command| match command {
            Command::Request {
                message: ClientMessage::Direct(request),
                purpose: Purpose::ServerPhoto(step),
                ..
            } => Some((request.clone(), *step)),
            _ => None,
        })
        .collect()
}

/// F361, F366: only an admin of a server that enables it opens the dialog;
/// it closes when the server turns its picture off.
#[test]
fn only_an_admin_opens_the_dialog_and_it_closes_when_disabled() {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Member);
    harness.intent(act(ServerPhotoIntent::Open(UN)));
    assert_eq!(dialog(&harness), None);

    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Admin);
    photo_feature(&mut harness, FeatureState::Disabled);
    harness.intent(act(ServerPhotoIntent::Open(UN)));
    assert_eq!(dialog(&harness), None);
    photo_feature(&mut harness, FeatureState::Enabled);
    harness.intent(act(ServerPhotoIntent::Open(UN)));
    let view = dialog(&harness).unwrap();
    assert!(view.choose);
    assert_eq!(view.remove, None);
    photo_feature(&mut harness, FeatureState::Disabled);
    assert_eq!(dialog(&harness), None);
}

/// F361, F297: the same preparation as the profile picture judges the
/// file, and its refusals name the picture of the server; a stale ticket
/// is ignored and nothing is sent.
#[test]
fn the_profile_preparation_judges_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let file = |name: &str, bytes: &[u8]| {
        let path = dir.path().join(name);
        std::fs::write(&path, bytes).unwrap();
        read_photo(&path)
    };
    let gif = b"GIF89a\x01\x00\x01\x00\x00\x00\x00;";
    let heavy = vec![0_u8; 2 * 1024 * 1024 + 1];
    let cases = [
        (
            file("a.gif", gif),
            "Les GIF ne sont pas acceptés comme photo du serveur.",
        ),
        (file("b.png", &heavy), "Image trop lourde (2 Mo au plus)."),
        (
            file("c.png", b"not a picture"),
            "Ce fichier n'est pas une image PNG, JPEG ou WebP.",
        ),
    ];
    for (outcome, said) in cases {
        let mut harness = Harness::new();
        let ticket = chosen(&mut harness);
        harness.model.photo_prepared(ticket + 1000, Ok(prepared()));
        assert_eq!(dialog(&harness).unwrap().error, None);
        harness.model.photo_prepared(ticket, outcome);
        let view = dialog(&harness).unwrap();
        assert_eq!(view.error.as_deref(), Some(said));
        assert_eq!(view.save, None);
        assert!(harness.intent(act(ServerPhotoIntent::Save)).is_empty());
    }
}

/// F361: "Save" of the preview sends it with `begin_upload` of target
/// `server_photo`, then `set_server_photo`; its `ack` closes the dialog.
#[test]
fn save_uploads_then_sets_the_server_picture() {
    let mut harness = Harness::new();
    let ticket = chosen(&mut harness);
    harness.model.photo_prepared(ticket, Ok(prepared()));
    let view = dialog(&harness).unwrap();
    assert!(view.preview.is_some() && view.photo.is_some());
    let commands = harness.intent(act(ServerPhotoIntent::Save));
    let [Command::Upload(order)] = commands.as_slice() else {
        panic!("upload expected: {commands:?}");
    };
    assert_eq!(order.target, UploadTarget::ServerPhoto);
    assert_eq!(
        order.spec.content,
        UploadContent::Avatar {
            format: AvatarFormat::Jpeg,
            side: AvatarPixels::new(200).unwrap()
        }
    );
    // One at a time.
    assert_eq!(dialog(&harness).unwrap().save, None);
    let (send, upload) = (order.send, UploadId::new(4).unwrap());
    let begun = TransferEvent::Begun {
        server: UN,
        send,
        index: 0,
        upload,
    };
    harness.model.transfer_event(begun, &harness.states);
    let done = TransferEvent::Sent { send, index: 0 };
    let commands = harness.model.transfer_event(done, &harness.states);
    let set = DirectRequest::SetServerPhoto { upload_id: upload };
    assert_eq!(sent(&commands), [(set, ServerPhotoStep::Set)]);
    let purpose = Purpose::ServerPhoto(ServerPhotoStep::Set);
    harness
        .model
        .request_answered(UN, purpose, Ok(()), &harness.states);
    assert_eq!(dialog(&harness), None);
}

/// F361: a refusal is said in the dialog; a server that turned its
/// picture off in the meantime says so; the upload left waiting is
/// cancelled.
#[test]
fn a_refused_picture_is_said_in_the_dialog() {
    let mut harness = Harness::new();
    let ticket = chosen(&mut harness);
    harness.model.photo_prepared(ticket, Ok(prepared()));
    let commands = harness.intent(act(ServerPhotoIntent::Save));
    let [Command::Upload(order)] = commands.as_slice() else {
        panic!("upload expected: {commands:?}");
    };
    let failed = TransferEvent::UploadFailed {
        send: order.send,
        index: 0,
        why: TransferWhy::Refused(ErrorCode::ServerPhotoDisabled),
    };
    harness.model.transfer_event(failed, &harness.states);
    let view = dialog(&harness).unwrap();
    assert_eq!(
        view.error.as_deref(),
        Some("La photo du serveur est désactivée sur ce serveur.")
    );
    assert!(view.choose);
}

/// F362, F377: "Remove the picture" asks « Retirer la photo ? »; Escape
/// closes only the question, "Remove" sends `remove_server_photo`, and
/// nothing is sent without it.
#[test]
fn removal_asks_first_and_escape_cancels() {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Admin);
    photo_changed(&mut harness, Some("s1"));
    harness.intent(act(ServerPhotoIntent::Open(UN)));
    assert!(
        harness
            .intent(act(ServerPhotoIntent::ConfirmRemove))
            .is_empty()
    );
    let remove = dialog(&harness).unwrap().remove.unwrap();
    assert!(harness.intent(remove).is_empty());
    assert!(dialog(&harness).unwrap().confirm.is_some());
    harness.intent(Intent::Cancel);
    let view = dialog(&harness).unwrap();
    assert_eq!(view.confirm, None);

    harness.intent(act(ServerPhotoIntent::Remove));
    let commands = harness.intent(act(ServerPhotoIntent::ConfirmRemove));
    assert_eq!(
        sent(&commands),
        [(DirectRequest::RemoveServerPhoto, ServerPhotoStep::Remove)]
    );
    let purpose = Purpose::ServerPhoto(ServerPhotoStep::Remove);
    harness
        .model
        .request_answered(UN, purpose, Ok(()), &harness.states);
    assert_eq!(dialog(&harness), None);
    // Escape on the dialog closes it.
    harness.intent(act(ServerPhotoIntent::Open(UN)));
    harness.intent(Intent::Cancel);
    assert_eq!(dialog(&harness), None);
}

/// F361: the dialog closed before the answer, a refusal is said in the
/// banner.
#[test]
fn a_refusal_after_the_dialog_closed_goes_to_the_banner() {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Admin);
    photo_changed(&mut harness, Some("s1"));
    harness.intent(act(ServerPhotoIntent::Open(UN)));
    harness.intent(act(ServerPhotoIntent::Remove));
    harness.intent(act(ServerPhotoIntent::ConfirmRemove));
    harness.intent(Intent::Cancel);
    let purpose = Purpose::ServerPhoto(ServerPhotoStep::Remove);
    let refused = Err(RequestError::Rejected(ErrorCode::Forbidden));
    harness
        .model
        .request_answered(UN, purpose, refused, &harness.states);
    assert_eq!(
        harness.view().notice.as_deref(),
        Some("Photo du serveur non enregistrée : Seul un admin change la photo du serveur.")
    );
}

/// F361, F377: while a picture is on its way, even from a closed dialog,
/// "Save" and "Remove" are not offered and nothing is sent, so a removal
/// never races an upload; the dialog says why.
#[test]
fn nothing_else_is_sent_while_a_picture_is_on_its_way() {
    let mut harness = Harness::new();
    let ticket = chosen(&mut harness);
    photo_changed(&mut harness, Some("s1"));
    harness.model.photo_prepared(ticket, Ok(prepared()));
    let commands = harness.intent(act(ServerPhotoIntent::Save));
    assert!(matches!(commands.as_slice(), [Command::Upload(_)]));
    harness.intent(Intent::Cancel);
    harness.intent(act(ServerPhotoIntent::Open(UN)));
    let view = dialog(&harness).unwrap();
    assert_eq!((view.remove, view.save, view.choose), (None, None, false));
    assert_eq!(
        view.note.as_deref(),
        Some("Une photo est déjà en cours d'envoi.")
    );
    harness.intent(act(ServerPhotoIntent::Remove));
    assert!(
        harness
            .intent(act(ServerPhotoIntent::ConfirmRemove))
            .is_empty()
    );
}

/// F377: after a refused file, or during a preparation, "Remove the
/// picture" still asks « Retirer la photo ? » and drops the file.
#[test]
fn removal_is_asked_after_a_refused_file_or_during_a_preparation() {
    for refused in [true, false] {
        let mut harness = Harness::new();
        let ticket = chosen(&mut harness);
        photo_changed(&mut harness, Some("s1"));
        if refused {
            harness
                .model
                .photo_prepared(ticket, Err(crate::profile::PhotoRefusal::Gif));
        }
        let remove = dialog(&harness).unwrap().remove.expect("remove offered");
        harness.intent(remove);
        let view = dialog(&harness).unwrap();
        assert!(view.confirm.is_some(), "refused: {refused}");
        assert_eq!(view.error, None);
        // The preparation that ends now is no longer awaited.
        harness.model.photo_prepared(ticket, Ok(prepared()));
        assert!(dialog(&harness).unwrap().preview.is_none());
    }
}

/// F362: a removal confirmed then the dialog closed by Escape: opened
/// again, "Choose" and "Remove" are greyed until the answer, which then
/// closes it.
#[test]
fn a_dialog_opened_again_waits_for_the_removal() {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Admin);
    photo_changed(&mut harness, Some("s1"));
    harness.intent(act(ServerPhotoIntent::Open(UN)));
    harness.intent(act(ServerPhotoIntent::Remove));
    assert_eq!(
        sent(&harness.intent(act(ServerPhotoIntent::ConfirmRemove))).len(),
        1
    );
    harness.intent(Intent::Cancel);
    assert_eq!(dialog(&harness), None);
    harness.intent(act(ServerPhotoIntent::Open(UN)));
    let view = dialog(&harness).unwrap();
    assert_eq!((view.choose, view.remove), (false, None));
    assert!(view.note.is_some());
    let purpose = Purpose::ServerPhoto(ServerPhotoStep::Remove);
    harness
        .model
        .request_answered(UN, purpose, Ok(()), &harness.states);
    assert_eq!(dialog(&harness), None);
    harness.intent(act(ServerPhotoIntent::Open(UN)));
    assert!(dialog(&harness).unwrap().choose);
}

/// F361: the dialog closes when I am no longer an admin.
#[test]
fn the_dialog_closes_when_the_admin_role_goes() {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Admin);
    harness.intent(act(ServerPhotoIntent::Open(UN)));
    assert!(dialog(&harness).is_some());
    harness.message(
        UN,
        ServerMessage::RoleChanged {
            user_id: super::user(super::ME),
            role: Role::Member,
        },
    );
    assert_eq!(dialog(&harness), None);
}
