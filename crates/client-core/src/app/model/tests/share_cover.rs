//! Share image covered (F185), without a network: everything the root
//! paints over the main window (each blocking window or
//! panel, the source picker) removes the image from the call view;
//! with nothing over it, it is there.

use disvoice_protocol::{ErrorCode, Role, ShareAudio};

use super::Harness;
use super::call::call;
use super::invite::link;
use super::share::{A, in_voice, started};
use super::share_picker::window;
use super::share_watch::{two_shares, watch};
use super::{BOB, open_card};
use crate::app::intent::{AdminIntent, DirectIntent, Intent, ShareIntent};
use crate::app::model::ShareEvent;
use crate::app::view::{ModalView, ShareStage};
use crate::fingerprint::Fingerprint;
use crate::servers::{ConnectionStatus, ServerEventKind, ServerId, StopReason};

/// What takes the place of the avatars, and whether the view says it is covered.
fn stage(harness: &Harness) -> (Option<ShareStage>, bool) {
    let shown = call(harness).expect("call view");
    let view = harness.view();
    assert_eq!(view.video_in_call().is_some(), !view.covered());
    (shown.share.map(|share| share.stage), view.covered())
}

/// Bob watched in the call view, with role `role`; a second
/// server connected in the background, for its alerts.
fn watching(role: Role) -> Harness {
    let mut harness = if role == Role::Member {
        two_shares()
    } else {
        let mut harness = in_voice(role);
        harness.message(A, started(BOB, ShareAudio::WithAudio));
        harness
    };
    watch(&mut harness, BOB);
    harness.connect_in_background(2, "Beta", Role::Member);
    assert_eq!(stage(&harness), (Some(ShareStage::Video), false));
    harness
}

fn stop_second(harness: &mut Harness, reason: StopReason) {
    harness.event(
        ServerId(2),
        ServerEventKind::Status(ConnectionStatus::Stopped(reason)),
    );
}

/// Opens, over the call view, the window that displays `kind`.
fn open(kind: usize) -> Harness {
    let mut harness = watching(if kind == 6 { Role::Admin } else { Role::Member });
    let intent = match kind {
        0 => Intent::OpenAddServer,
        4 => Intent::RemoveServer(A),
        5 => Intent::OpenSettings,
        6 => Intent::Admin(AdminIntent::Open),
        7 => Intent::OpenAdminToken,
        8 => open_card(BOB),
        9 => Intent::Direct(DirectIntent::NewConversation),
        _ => return open_by_event(harness, kind),
    };
    harness.intent(intent);
    harness
}

/// The alerts, opened by the server or by a link.
fn open_by_event(mut harness: Harness, kind: usize) -> Harness {
    match kind {
        1 => stop_second(
            &mut harness,
            StopReason::CertificateChanged {
                expected: Fingerprint::of_certificate(b"ancien"),
                presented: Fingerprint::of_certificate(b"nouveau"),
            },
        ),
        2 => {
            let (invite, text) = link("serveur1.example.org", b"usurpateur");
            let known = Fingerprint::of_certificate(b"serveur 1");
            harness.states.pins.insert(invite.address().clone(), known);
            harness.intent(Intent::OpenInvite(text));
        }
        _ => stop_second(
            &mut harness,
            StopReason::Refused(ErrorCode::PasswordRequired),
        ),
    }
    harness
}

/// Rank of each variant: the exhaustive `match` forces opening
/// every new window too.
fn rank(modal: &ModalView) -> usize {
    match modal {
        ModalView::AddServer(_) => 0,
        ModalView::Fingerprint(_) => 1,
        ModalView::InviteMismatch(_) => 2,
        ModalView::Password(_) => 3,
        ModalView::RemoveServer(_) => 4,
        ModalView::Settings(_) => 5,
        ModalView::Admin(_) => 6,
        ModalView::AdminToken(_) => 7,
        ModalView::MemberCard(_) => 8,
        ModalView::MemberPicker(_) => 9,
        ModalView::GroupName(_) => 10,
        ModalView::LeaveGroup(_) => 11,
        ModalView::ServerPhoto(_) => 12,
        ModalView::RemoveParticipant(_) => 13,
        ModalView::OpenLink(_) => 14,
    }
}

/// F185: each blocking window or panel covers the image.
#[test]
fn every_popup_covers_the_picture() {
    // The name of a group and its leaving need a displayed group: their
    // windows are modal like the others.
    for kind in 0..10 {
        let harness = open(kind);
        let modal = harness.view().modal.expect("open window");
        assert_eq!(rank(&modal), kind, "{modal:?}");
        assert_eq!(stage(&harness), (Some(ShareStage::Covered), true));
    }
}

/// F185: the source picker covers the image; cancelled, it comes back.
#[test]
fn the_source_picker_covers_the_picture() {
    let mut harness = watching(Role::Member);
    harness.intent(Intent::Share(ShareIntent::Open));
    let listed = ShareEvent::Listed(Some(vec![window(41, "Notes")]));
    harness.model.share_event(listed, &harness.states);
    assert!(harness.view().share.picker.is_some());
    assert_eq!(stage(&harness), (Some(ShareStage::Covered), true));
    harness.intent(Intent::Share(ShareIntent::CancelPicker));
    assert_eq!(stage(&harness), (Some(ShareStage::Video), false));
}
