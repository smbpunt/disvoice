//! Popups : clic extérieur sur une popup intacte ou modifiée, alerte
//! d'empreinte (F68, F69), Échap inchangé ; Tab, Maj+Tab et Entrée dans
//! les formulaires (F71, F72).

use disvoice_protocol::{ClientMessage, ErrorCode, Role};

use super::{BOB, Harness, user};
use crate::app::command::Command;
use crate::app::intent::{AdminIntent, AdminTab, AdminTarget, Field, Intent};
use crate::app::view::ModalView;
use crate::fingerprint::Fingerprint;
use crate::servers::{ConnectionStatus, ServerEventKind, ServerId, StopReason};

fn stop(harness: &mut Harness, reason: StopReason) {
    harness.event(
        ServerId(1),
        ServerEventKind::Status(ConnectionStatus::Stopped(reason)),
    );
}

fn admin_harness() -> Harness {
    let mut harness = Harness::new();
    harness.connect(1, "Alpha", Role::Admin);
    harness.intent(Intent::Admin(AdminIntent::Open));
    harness
}

/// Champ actif et numéro de son déplacement.
fn focus(harness: &Harness) -> (Option<Field>, u64) {
    let view = harness.view();
    (view.focus, view.focus_revision)
}

/// F68 : le formulaire d'ajout intact se ferme au clic extérieur ; une
/// fois modifié, le clic ne fait rien, mais Échap le ferme toujours.
#[test]
fn outside_click_closes_an_untouched_form_only() {
    let mut harness = Harness::new();
    harness.intent(Intent::OpenAddServer);
    harness.intent(Intent::DismissOutside);
    assert_eq!(harness.view().modal, None);
    harness.intent(Intent::OpenAddServer);
    harness.intent(Intent::Edit(Field::Nickname, "alice".into()));
    harness.intent(Intent::DismissOutside);
    assert!(matches!(
        harness.view().modal,
        Some(ModalView::AddServer(_))
    ));
    harness.intent(Intent::Cancel);
    assert_eq!(harness.view().modal, None);
}

/// F68 : même règle pour le mot de passe redemandé, le jeton admin, la
/// fiche d'un utilisateur ; la page de réglages n'a pas d'extérieur.
#[test]
fn outside_click_on_other_popups() {
    let mut harness = Harness::new();
    harness.connect(1, "Alpha", Role::Member);
    stop(
        &mut harness,
        StopReason::Refused(ErrorCode::PasswordRequired),
    );
    harness.intent(Intent::Edit(Field::PromptPassword, "s".into()));
    harness.intent(Intent::DismissOutside);
    assert!(matches!(harness.view().modal, Some(ModalView::Password(_))));
    harness.intent(Intent::Edit(Field::PromptPassword, String::new()));
    harness.intent(Intent::Cancel);
    stop(&mut harness, StopReason::Refused(ErrorCode::WrongPassword));
    harness.intent(Intent::DismissOutside);
    assert_eq!(harness.view().modal, None);

    let mut harness = Harness::new();
    harness.connect(1, "Alpha", Role::Member);
    for open in [Intent::OpenAdminToken, Intent::OpenUser(user(BOB))] {
        harness.intent(open);
        assert!(harness.view().modal.is_some());
        harness.intent(Intent::DismissOutside);
        assert_eq!(harness.view().modal, None);
    }
    harness.intent(Intent::OpenAdminToken);
    harness.intent(Intent::Edit(Field::AdminToken, "ab".into()));
    harness.intent(Intent::DismissOutside);
    assert!(matches!(
        harness.view().modal,
        Some(ModalView::AdminToken(_))
    ));
    harness.intent(Intent::Cancel);
    harness.intent(Intent::OpenSettings);
    harness.intent(Intent::DismissOutside);
    assert!(matches!(harness.view().modal, Some(ModalView::Settings(_))));
}

/// F69 : l'alerte d'empreinte ne se ferme jamais au clic extérieur, ni
/// par Échap.
#[test]
fn outside_click_never_closes_the_fingerprint_alert() {
    let mut harness = Harness::new();
    harness.connect(1, "Alpha", Role::Member);
    stop(
        &mut harness,
        StopReason::CertificateChanged {
            expected: Fingerprint::of_certificate(b"ancien"),
            presented: Fingerprint::of_certificate(b"nouveau"),
        },
    );
    for intent in [Intent::DismissOutside, Intent::Cancel] {
        assert!(harness.intent(intent).is_empty());
        assert!(matches!(
            harness.view().modal,
            Some(ModalView::Fingerprint(_))
        ));
    }
}

/// F68, F70 : la confirmation du retrait, intacte, se ferme au clic
/// extérieur sans rien retirer.
#[test]
fn outside_click_cancels_a_removal() {
    let mut harness = Harness::new();
    harness.connect(1, "Alpha", Role::Member);
    harness.intent(Intent::RemoveServer(ServerId(1)));
    assert!(harness.intent(Intent::DismissOutside).is_empty());
    assert_eq!(harness.view().modal, None);
    assert_eq!(harness.view().servers.len(), 1);
}

/// F68 : le menu d'administration intact se ferme ; un renommage en cours
/// le garde ouvert, et Échap annule d'abord le renommage, comme avant.
#[test]
fn outside_click_keeps_an_administration_in_progress() {
    let mut harness = admin_harness();
    harness.intent(Intent::Admin(AdminIntent::ShowTab(AdminTab::Members)));
    harness.intent(Intent::DismissOutside);
    assert_eq!(harness.view().modal, None);
    harness.intent(Intent::Admin(AdminIntent::Open));
    let target = AdminTarget::Channel(super::channel(super::DISCUSSION));
    harness.intent(Intent::Admin(AdminIntent::StartRename(target)));
    harness.intent(Intent::DismissOutside);
    let Some(ModalView::Admin(admin)) = harness.view().modal else {
        panic!("menu d'administration attendu");
    };
    assert!(admin.rename.is_some());
    harness.intent(Intent::Cancel);
    let Some(ModalView::Admin(admin)) = harness.view().modal else {
        panic!("menu d'administration attendu");
    };
    assert_eq!(admin.rename, None);
    harness.intent(Intent::DismissOutside);
    assert_eq!(harness.view().modal, None);
}

/// F71 : Tab et Maj+Tab parcourent le formulaire d'ajout et bouclent ; le
/// champ d'où part Tab est celui que l'interface signale.
#[test]
fn tab_moves_through_the_add_server_form() {
    let mut harness = Harness::new();
    harness.intent(Intent::OpenAddServer);
    assert_eq!(focus(&harness), (Some(Field::Host), 0));
    harness.intent(Intent::FocusNext(Field::Host));
    let (field, first) = focus(&harness);
    assert_eq!(field, Some(Field::Port));
    // L'utilisateur a cliqué dans « Hôte » : Tab repart de là, et le
    // numéro change même si le champ est le même.
    harness.intent(Intent::FocusNext(Field::Host));
    let (field, second) = focus(&harness);
    assert_eq!(field, Some(Field::Port));
    assert!(second > first);
    harness.intent(Intent::FocusPrevious(Field::Host));
    assert_eq!(focus(&harness).0, Some(Field::Password));
    harness.intent(Intent::FocusNext(Field::Password));
    assert_eq!(focus(&harness).0, Some(Field::Host));
    // Rouvert, le formulaire repart du premier champ.
    harness.intent(Intent::Cancel);
    harness.intent(Intent::OpenAddServer);
    assert_eq!(focus(&harness), (Some(Field::Host), 0));
    // Un champ d'un autre formulaire n'est pas accepté.
    harness.intent(Intent::FocusNext(Field::ServerName));
    assert_eq!(focus(&harness), (Some(Field::Host), 0));
}

/// F71 : Tab dans l'administration suit l'onglet affiché.
#[test]
fn tab_moves_through_administration_tabs() {
    let mut harness = admin_harness();
    assert_eq!(focus(&harness).0, None);
    harness.intent(Intent::FocusNext(Field::NewCategory));
    assert_eq!(focus(&harness).0, Some(Field::NewChannel));
    harness.intent(Intent::FocusNext(Field::NewChannel));
    assert_eq!(focus(&harness).0, Some(Field::NewCategory));
    harness.intent(Intent::Admin(AdminIntent::ShowTab(AdminTab::Server)));
    assert_eq!(focus(&harness).0, None);
    harness.intent(Intent::FocusNext(Field::ServerName));
    assert_eq!(focus(&harness).0, Some(Field::ServerPassword));
    harness.intent(Intent::FocusPrevious(Field::ServerName));
    assert_eq!(focus(&harness).0, Some(Field::ServerPassword));
}

/// F72 : Entrée valide chaque formulaire, sauf l'onglet « Identité ».
#[test]
fn enter_submits_each_form() {
    let mut harness = Harness::new();
    harness.intent(Intent::OpenAddServer);
    harness.intent(Intent::Edit(Field::Host, "h.example.org".into()));
    harness.intent(Intent::Edit(Field::Nickname, "alice".into()));
    let commands = harness.intent(Intent::Submit(Field::Port));
    assert!(matches!(commands.as_slice(), [Command::Connect { .. }]));

    let mut harness = admin_harness();
    harness.intent(Intent::Admin(AdminIntent::ShowTab(AdminTab::Server)));
    harness.intent(Intent::Edit(Field::ServerPassword, "sésame".into()));
    let commands = harness.intent(Intent::Submit(Field::ServerPassword));
    assert!(matches!(
        commands.as_slice(),
        [Command::Request {
            message: ClientMessage::SetServerPassword { password: Some(_) },
            ..
        }]
    ));
    harness.intent(Intent::Cancel);
    harness.intent(Intent::OpenSettings);
    harness.intent(Intent::ShowSettingsTab(
        crate::app::intent::SettingsTab::Identity,
    ));
    harness.intent(Intent::Edit(Field::IdentityPath, "/tmp/id.json".into()));
    assert!(
        harness
            .intent(Intent::Submit(Field::IdentityPath))
            .is_empty()
    );
}
