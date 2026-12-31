//! Upload of my picture (F298): one at a time, "Save" greyed with its
//! reason meanwhile; an upload left waiting on the server after a refused
//! `set_avatar` is cancelled there.

use crate::state::Role;
use disvoice_protocol::{
    AvatarSize, ClientMessage, ErrorCode, FileRequest, MAX_AVATAR_BYTES, UploadId,
};

use super::Harness;
use super::profile_page::{ALPHA, BETA, answer, mine, profile, sent};
use super::profile_photo::{chosen, prepared};
use crate::app::command::{Command, Purpose};
use crate::app::intent::{Intent, ProfileIntent};
use crate::app::model::transfers::TransferEvent;
use crate::app::panels::profile::ProfilePart;
use crate::app::view::profile::PhotoStageView;
use crate::i18n::TransferWhy;
use crate::servers::RequestError;

const UPLOAD: u64 = 9;

/// Alpha shown, the previewed picture saved: the send of its upload.
fn saved(harness: &mut Harness) -> crate::app::intent::SendId {
    let ticket = chosen(harness);
    harness.model.photo_prepared(ticket, Ok(prepared()));
    let commands = harness.intent(Intent::Profile(ProfileIntent::SavePhoto));
    let [Command::Upload(order)] = commands.as_slice() else {
        panic!("upload expected: {commands:?}");
    };
    order.send
}

/// Alpha shown, my picture received by the server: `set_avatar` sent.
fn received(harness: &mut Harness) {
    let send = saved(harness);
    let upload = UploadId::new(UPLOAD).unwrap();
    let begun = TransferEvent::Begun {
        server: ALPHA,
        send,
        index: 0,
        upload,
    };
    harness.model.transfer_event(begun, &harness.states);
    let sent_event = TransferEvent::Sent { send, index: 0 };
    let commands = harness.model.transfer_event(sent_event, &harness.states);
    assert_eq!(sent(&commands).len(), 1);
}

fn cancels(commands: &[Command]) -> bool {
    commands.iter().any(|command| {
        matches!(
            command,
            Command::Request {
                message: ClientMessage::Files(FileRequest::CancelUpload { upload_id }),
                purpose: Purpose::CancelUpload,
                ..
            } if upload_id.get() == UPLOAD
        )
    })
}

/// F298: `set_avatar` refused or cut off leaves the upload waiting on the
/// server, counted in its quota: it is cancelled; not after `not_an_image`
/// nor `unknown_upload`, where it no longer exists.
#[test]
fn a_refused_set_avatar_cancels_the_upload_left_waiting() {
    let too_large = ErrorCode::AvatarTooLarge {
        max_bytes: AvatarSize::new(MAX_AVATAR_BYTES).unwrap(),
    };
    let cases = [
        (RequestError::Rejected(too_large), true),
        (RequestError::Rejected(ErrorCode::ProfilePartDisabled), true),
        (RequestError::Interrupted, true),
        (RequestError::Rejected(ErrorCode::NotAnImage), false),
        (RequestError::Rejected(ErrorCode::UnknownUpload), false),
    ];
    for (error, cancelled) in cases {
        let mut harness = Harness::new();
        received(&mut harness);
        let purpose = Purpose::Profile(ProfilePart::Photo);
        let label = format!("{error:?}");
        let commands = harness
            .model
            .request_answered(ALPHA, purpose, Err(error), &harness.states);
        assert_eq!(cancels(&commands), cancelled, "{label}");
    }
}

/// F298: while my picture is sent to Alpha, "Save" of a picture for Beta
/// is greyed with its reason and sends nothing; the preview stays, and
/// goes once Alpha's upload ends.
#[test]
fn save_is_greyed_while_a_picture_is_being_sent() {
    let mut harness = Harness::new();
    let send = saved(&mut harness);
    harness.connect_in_background(2, "Beta", Role::Member);
    assert_eq!(mine(&harness).photo.unwrap().blocked, None);

    let commands = harness.intent(Intent::Profile(ProfileIntent::ChooseServer(BETA)));
    answer(&mut harness, BETA, &commands, profile(None, &[]));
    let path = std::path::PathBuf::from("/tmp/autre.png");
    let commands = harness.intent(Intent::Profile(ProfileIntent::PhotoChosen(path)));
    let [Command::PreparePhoto { ticket, .. }] = commands.as_slice() else {
        panic!("preparation expected: {commands:?}");
    };
    harness.model.photo_prepared(*ticket, Ok(prepared()));
    let photo = mine(&harness).photo.unwrap();
    assert_eq!(
        photo.blocked.as_deref(),
        Some("Une photo est déjà en cours d'envoi.")
    );
    let commands = harness.intent(Intent::Profile(ProfileIntent::SavePhoto));
    assert!(commands.is_empty(), "{commands:?}");
    assert!(matches!(
        mine(&harness).photo.unwrap().stage,
        PhotoStageView::Preview { .. }
    ));

    let failed = TransferEvent::UploadFailed {
        send,
        index: 0,
        why: TransferWhy::Refused(ErrorCode::UploadIncomplete),
    };
    harness.model.transfer_event(failed, &harness.states);
    assert_eq!(mine(&harness).photo.unwrap().blocked, None);
    let commands = harness.intent(Intent::Profile(ProfileIntent::SavePhoto));
    assert!(matches!(commands.as_slice(), [Command::Upload(_)]));
}
