//! Picture of the "Profile" tab (F297, F298, F302): prepared outside the
//! model, shown, then sent with `begin_upload` of target `avatar` and
//! `set_avatar`; "Cancel" sends nothing; refusals said.

use std::sync::Arc;

use disvoice_protocol::{
    AvatarFormat, AvatarId, AvatarPixels, ErrorCode, ProfileEvent, ProfileRequest, QuotaScope,
    Role, ServerMessage, UploadContent, UploadId, UploadTarget,
};

use super::Harness;
use super::profile_page::{ALPHA, answer, mine, open, profile, sent};
use crate::app::command::{Command, Purpose};
use crate::app::intent::{Intent, ProfileIntent};
use crate::app::model::transfers::TransferEvent;
use crate::app::panels::profile::ProfilePart;
use crate::app::view::profile::{PartView, PhotoStageView};
use crate::i18n::TransferWhy;
use crate::profile::{PhotoRefusal, PreparedPhoto};
use crate::servers::RequestError;

pub(super) fn prepared() -> PreparedPhoto {
    PreparedPhoto {
        bytes: Arc::from(&b"jpeg"[..]),
        format: AvatarFormat::Jpeg,
        side: AvatarPixels::new(200).unwrap(),
    }
}

/// The tab open on Alpha, my profile read, a file chosen: the ticket of
/// its preparation.
pub(super) fn chosen(harness: &mut Harness) -> u64 {
    harness.connect(1, "Alpha", Role::Member);
    let commands = open(harness);
    let mut read = profile(None, &[]);
    read.avatar = Some(AvatarId::new("a_1").unwrap());
    answer(harness, ALPHA, &commands, read);
    let path = std::path::PathBuf::from("/tmp/moi.jpg");
    let commands = harness.intent(Intent::Profile(ProfileIntent::PhotoChosen(path.clone())));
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
    assert_eq!(
        mine(harness).photo.unwrap().stage,
        PhotoStageView::Preparing
    );
    *ticket
}

/// F298: "Cancel" of the preview sends nothing and forgets the picture.
#[test]
fn cancel_of_the_preview_sends_nothing() {
    let mut harness = Harness::new();
    let ticket = chosen(&mut harness);
    harness.model.photo_prepared(ticket, Ok(prepared()));
    let stage = mine(&harness).photo.unwrap().stage;
    assert!(matches!(stage, PhotoStageView::Preview { key, .. } if key == ticket));
    let commands = harness.intent(Intent::Profile(ProfileIntent::CancelPhoto));
    assert!(commands.is_empty(), "{commands:?}");
    assert_eq!(mine(&harness).photo.unwrap().stage, PhotoStageView::Idle);
    assert!(
        harness
            .intent(Intent::Profile(ProfileIntent::SavePhoto))
            .is_empty()
    );
}

/// F297: a refusal of the client is shown; nothing is sent. An older
/// preparation is ignored.
#[test]
fn a_refused_file_is_said_and_never_sent() {
    let mut harness = Harness::new();
    let ticket = chosen(&mut harness);
    harness.model.photo_prepared(ticket + 1000, Ok(prepared()));
    assert_eq!(
        mine(&harness).photo.unwrap().stage,
        PhotoStageView::Preparing
    );
    harness.model.photo_prepared(ticket, Err(PhotoRefusal::Gif));
    assert_eq!(
        mine(&harness).photo.unwrap().stage,
        PhotoStageView::Refused("Les GIF ne sont pas acceptés comme photo de profil.".into())
    );
    assert!(
        harness
            .intent(Intent::Profile(ProfileIntent::SavePhoto))
            .is_empty()
    );
}

/// F298: "Save" sends the prepared bytes with `begin_upload` of target
/// `avatar`, then `set_avatar` once they are received; its `ack` says it.
#[test]
fn save_uploads_then_sets_the_picture() {
    let mut harness = Harness::new();
    let ticket = chosen(&mut harness);
    harness.model.photo_prepared(ticket, Ok(prepared()));
    let commands = harness.intent(Intent::Profile(ProfileIntent::SavePhoto));
    let [Command::Upload(order)] = commands.as_slice() else {
        panic!("upload expected: {commands:?}");
    };
    assert_eq!(order.target, UploadTarget::Avatar);
    assert_eq!(
        order.spec.content,
        UploadContent::Avatar {
            format: AvatarFormat::Jpeg,
            side: AvatarPixels::new(200).unwrap()
        }
    );
    assert_eq!(order.spec.size.get(), 4);
    assert_eq!(mine(&harness).photo.unwrap().state, PartView::Saving);
    let send = order.send;
    let upload = UploadId::new(1).unwrap();
    let begun = TransferEvent::Begun {
        server: ALPHA,
        send,
        index: 0,
        upload,
    };
    assert!(
        harness
            .model
            .transfer_event(begun, &harness.states)
            .is_empty()
    );
    let commands = harness
        .model
        .transfer_event(TransferEvent::Sent { send, index: 0 }, &harness.states);
    let set = ProfileRequest::SetAvatar { upload_id: upload };
    assert_eq!(sent(&commands), [(set, ProfilePart::Photo)]);
    // `avatar_changed` may come before the `ack`.
    let changed = ServerMessage::Profile(ProfileEvent::AvatarChanged {
        user_id: super::user(super::ME),
        avatar: Some(AvatarId::new("a_2").unwrap()),
    });
    harness.message(ALPHA, changed);
    let purpose = Purpose::Profile(ProfilePart::Photo);
    harness
        .model
        .request_answered(ALPHA, purpose, Ok(()), &harness.states);
    let photo = mine(&harness).photo.unwrap();
    assert_eq!(photo.state, PartView::Saved);
    assert!(photo.has_photo);
}

/// F298: the server refusing the bytes (`not_an_image`) is said; the
/// picture is to be chosen again.
#[test]
fn a_refused_upload_is_said() {
    let mut harness = Harness::new();
    let ticket = chosen(&mut harness);
    harness.model.photo_prepared(ticket, Ok(prepared()));
    let commands = harness.intent(Intent::Profile(ProfileIntent::SavePhoto));
    let [Command::Upload(order)] = commands.as_slice() else {
        panic!("upload expected: {commands:?}");
    };
    let failed = TransferEvent::UploadFailed {
        send: order.send,
        index: 0,
        why: TransferWhy::Refused(ErrorCode::NotAnImage),
    };
    assert!(
        harness
            .model
            .transfer_event(failed, &harness.states)
            .is_empty()
    );
    let photo = mine(&harness).photo.unwrap();
    assert_eq!(
        photo.state,
        PartView::Failed("Le serveur n'a pas reconnu l'image : choisissez-la de nouveau.".into())
    );
    assert_eq!(photo.stage, PhotoStageView::Idle);
    // A new choice is possible.
    let path = std::path::PathBuf::from("/tmp/autre.png");
    let commands = harness.intent(Intent::Profile(ProfileIntent::PhotoChosen(path)));
    assert!(matches!(
        commands.as_slice(),
        [Command::PreparePhoto { .. }]
    ));
}

/// F259: the quota, refused at `begin_upload`, is said in the tab; once
/// begun, a failed upload is cancelled on the server.
#[test]
fn the_quota_is_said_and_a_begun_upload_cancelled() {
    let mut harness = Harness::new();
    let ticket = chosen(&mut harness);
    harness.model.photo_prepared(ticket, Ok(prepared()));
    let commands = harness.intent(Intent::Profile(ProfileIntent::SavePhoto));
    let [Command::Upload(order)] = commands.as_slice() else {
        panic!("upload expected: {commands:?}");
    };
    let quota = TransferEvent::UploadFailed {
        send: order.send,
        index: 0,
        why: TransferWhy::Refused(ErrorCode::StorageQuotaReached {
            scope: QuotaScope::Member,
        }),
    };
    assert!(
        harness
            .model
            .transfer_event(quota, &harness.states)
            .is_empty()
    );
    assert_eq!(
        mine(&harness).photo.unwrap().state,
        PartView::Failed("Vous avez atteint votre quota de fichiers sur ce serveur.".into())
    );

    let ticket = chosen_again(&mut harness);
    harness.model.photo_prepared(ticket, Ok(prepared()));
    let commands = harness.intent(Intent::Profile(ProfileIntent::SavePhoto));
    let [Command::Upload(order)] = commands.as_slice() else {
        panic!("upload expected: {commands:?}");
    };
    let send = order.send;
    let upload = UploadId::new(7).unwrap();
    let begun = TransferEvent::Begun {
        server: ALPHA,
        send,
        index: 0,
        upload,
    };
    assert!(
        harness
            .model
            .transfer_event(begun, &harness.states)
            .is_empty()
    );
    let lost = TransferEvent::UploadFailed {
        send,
        index: 0,
        why: TransferWhy::Refused(ErrorCode::UploadIncomplete),
    };
    let commands = harness.model.transfer_event(lost, &harness.states);
    assert!(matches!(
        commands.as_slice(),
        [Command::Request {
            purpose: Purpose::CancelUpload,
            ..
        }]
    ));
}

/// A new file chosen in the open tab: the ticket of its preparation.
fn chosen_again(harness: &mut Harness) -> u64 {
    let path = std::path::PathBuf::from("/tmp/autre.png");
    let commands = harness.intent(Intent::Profile(ProfileIntent::PhotoChosen(path)));
    let [Command::PreparePhoto { ticket, .. }] = commands.as_slice() else {
        panic!("preparation expected: {commands:?}");
    };
    *ticket
}

/// F302, F377: « Retirer » of « Retirer la photo ? » sends
/// `remove_avatar` of my own; without a picture (`not_found`), it is said.
#[test]
fn remove_my_picture() {
    let mut harness = Harness::new();
    chosen(&mut harness);
    assert!(mine(&harness).photo.unwrap().has_photo);
    harness.intent(Intent::Profile(ProfileIntent::RemovePhoto));
    let commands = harness.intent(Intent::Profile(ProfileIntent::ConfirmRemovePhoto));
    let removed = ProfileRequest::RemoveAvatar {
        user_id: super::user(super::ME),
    };
    assert_eq!(sent(&commands), [(removed, ProfilePart::RemovePhoto)]);
    let purpose = Purpose::Profile(ProfilePart::RemovePhoto);
    harness
        .model
        .request_answered(ALPHA, purpose.clone(), Ok(()), &harness.states);
    let photo = mine(&harness).photo.unwrap();
    assert_eq!(photo.state, PartView::Saved);
    assert!(!photo.has_photo);
    assert!(
        harness
            .intent(Intent::Profile(ProfileIntent::RemovePhoto))
            .is_empty()
    );
    let missing = RequestError::Rejected(ErrorCode::NotFound);
    harness
        .model
        .request_answered(ALPHA, purpose, Err(missing), &harness.states);
    assert_eq!(
        mine(&harness).photo.unwrap().state,
        PartView::Failed("Vous n'avez pas de photo sur ce serveur.".into())
    );
}
