//! Image du partage couverte (F185), sans réseau : tout ce que la racine
//! peint par-dessus la fenêtre principale (chaque fenêtre bloquante ou
//! panneau, le sélecteur de source) retire l'image de la vue d'appel ;
//! sans rien par-dessus, elle y est.

use disvoice_protocol::{ErrorCode, Role, ShareAudio};

use super::Harness;
use super::call::call;
use super::invite::link;
use super::share::{A, in_voice, started};
use super::share_picker::window;
use super::share_watch::{two_shares, watch};
use super::{BOB, user};
use crate::app::intent::{AdminIntent, Intent, ShareIntent};
use crate::app::model::ShareEvent;
use crate::app::view::{ModalView, ShareStage};
use crate::fingerprint::Fingerprint;
use crate::servers::{ConnectionStatus, ServerEventKind, ServerId, StopReason};

/// Ce qui prend la place des avatars, et si la vue le dit couvert.
fn stage(harness: &Harness) -> (Option<ShareStage>, bool) {
    let shown = call(harness).expect("vue d'appel");
    let view = harness.view();
    assert_eq!(view.share_in_call(), !view.covered());
    (shown.share.map(|share| share.stage), view.covered())
}

/// Bob regardé dans la vue d'appel, avec le rôle `role` ; un second
/// serveur connecté en arrière-plan, pour ses alertes.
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

/// Ouvre, par-dessus la vue d'appel, la fenêtre qui affiche `kind`.
fn open(kind: usize) -> Harness {
    let mut harness = watching(if kind == 6 { Role::Admin } else { Role::Member });
    let intent = match kind {
        0 => Intent::OpenAddServer,
        4 => Intent::RemoveServer(A),
        5 => Intent::OpenSettings,
        6 => Intent::Admin(AdminIntent::Open),
        7 => Intent::OpenAdminToken,
        8 => Intent::OpenUser(user(BOB)),
        _ => return open_by_event(harness, kind),
    };
    harness.intent(intent);
    harness
}

/// Les alertes, ouvertes par le serveur ou par un lien.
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

/// Rang de chaque variante : le `match` exhaustif force à ouvrir aussi
/// toute nouvelle fenêtre.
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
        ModalView::User(_) => 8,
    }
}

/// F185 : chaque fenêtre bloquante ou panneau couvre l'image.
#[test]
fn every_popup_covers_the_picture() {
    for kind in 0..9 {
        let harness = open(kind);
        let modal = harness.view().modal.expect("fenêtre ouverte");
        assert_eq!(rank(&modal), kind, "{modal:?}");
        assert_eq!(stage(&harness), (Some(ShareStage::Covered), true));
    }
}

/// F185 : le sélecteur de source couvre l'image ; annulé, elle revient.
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
