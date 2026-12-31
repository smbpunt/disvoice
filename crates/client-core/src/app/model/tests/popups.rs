//! Popups: outside click on an untouched or modified popup, fingerprint
//! alert (F68, F69), Esc unchanged; Tab, Shift+Tab and Enter in
//! the forms (F71, F72).

use crate::state::Role;
use disvoice_protocol::{ClientMessage, ErrorCode};

use super::{BOB, Harness, open_card};
use crate::app::command::Command;
use crate::app::inline_edit::EditTarget;
use crate::app::intent::{
    AdminChannelIntent, AdminIntent, AdminTab, AdminTarget, Field, GestureIntent, Intent,
};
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

/// Active field and number of its move.
fn focus(harness: &Harness) -> (Option<Field>, u64) {
    let view = harness.view();
    (view.focus, view.focus_revision)
}

/// F68: the untouched add form closes on an outside click; once
/// modified, the click does nothing, but Esc still closes it.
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

/// F68: same rule for the password asked again, the admin token, the
/// user's card; the settings page has no outside.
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
    for open in [Intent::OpenAdminToken, open_card(BOB)] {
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

/// F69: the fingerprint alert never closes on an outside click, nor
/// by Esc.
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

/// F68, F70: the removal confirmation, untouched, closes on an
/// outside click without removing anything.
#[test]
fn outside_click_cancels_a_removal() {
    let mut harness = Harness::new();
    harness.connect(1, "Alpha", Role::Member);
    harness.intent(Intent::RemoveServer(ServerId(1)));
    assert!(harness.intent(Intent::DismissOutside).is_empty());
    assert_eq!(harness.view().modal, None);
    assert_eq!(harness.view().servers.len(), 1);
}

/// F68: no click closes the administration page, whatever is in progress; Esc
/// cancels a rename first, then closes it.
#[test]
fn no_outside_click_closes_the_administration() {
    let mut harness = admin_harness();
    let shown = |harness: &Harness| match harness.view().modal {
        Some(ModalView::Admin(_)) => Some(harness.view().renaming.is_some()),
        _ => None,
    };
    harness.intent(Intent::DismissOutside);
    assert_eq!(shown(&harness), Some(false));
    let target = AdminTarget::Channel(super::channel(super::DISCUSSION));
    let edit = GestureIntent::EditName(EditTarget::Place(ServerId(1), target));
    harness.intent(Intent::Gesture(edit));
    harness.intent(Intent::DismissOutside);
    assert_eq!(shown(&harness), Some(true));
    harness.intent(Intent::Cancel);
    assert_eq!(shown(&harness), Some(false));
    harness.intent(Intent::Cancel);
    assert_eq!(shown(&harness), None);
}

/// F71: Tab and Shift+Tab walk through the add form and wrap around; the
/// field Tab starts from is the one the interface reports.
#[test]
fn tab_moves_through_the_add_server_form() {
    let mut harness = Harness::new();
    harness.intent(Intent::OpenAddServer);
    assert_eq!(focus(&harness), (Some(Field::Host), 0));
    harness.intent(Intent::FocusNext(Field::Host));
    let (field, first) = focus(&harness);
    assert_eq!(field, Some(Field::Port));
    // The user clicked in "Hôte": Tab restarts from there, and the
    // number changes even if the field is the same.
    harness.intent(Intent::FocusNext(Field::Host));
    let (field, second) = focus(&harness);
    assert_eq!(field, Some(Field::Port));
    assert!(second > first);
    harness.intent(Intent::FocusPrevious(Field::Host));
    assert_eq!(focus(&harness).0, Some(Field::Password));
    harness.intent(Intent::FocusNext(Field::Password));
    assert_eq!(focus(&harness).0, Some(Field::Host));
    // Reopened, the form restarts from the first field.
    harness.intent(Intent::Cancel);
    harness.intent(Intent::OpenAddServer);
    assert_eq!(focus(&harness), (Some(Field::Host), 0));
    // A field of another form is not accepted.
    harness.intent(Intent::FocusNext(Field::ServerPassword));
    assert_eq!(focus(&harness), (Some(Field::Host), 0));
}

/// F71: Tab in administration follows the displayed tab.
#[test]
fn tab_moves_through_administration_tabs() {
    let mut harness = admin_harness();
    assert_eq!(focus(&harness).0, None);
    let open = AdminIntent::Channels(AdminChannelIntent::NewCategory);
    harness.intent(Intent::Admin(open));
    assert_eq!(focus(&harness).0, Some(Field::NewCategory));
    harness.intent(Intent::FocusNext(Field::NewCategory));
    assert_eq!(focus(&harness).0, Some(Field::NewChannel));
    harness.intent(Intent::FocusNext(Field::NewChannel));
    assert_eq!(focus(&harness).0, Some(Field::NewCategory));
    harness.intent(Intent::Admin(AdminIntent::ShowTab(AdminTab::Server)));
    assert_eq!(focus(&harness).0, None);
    harness.intent(Intent::FocusNext(Field::ServerPassword));
    assert_eq!(focus(&harness).0, Some(Field::ServerPassword));
    harness.intent(Intent::FocusPrevious(Field::ServerPassword));
    assert_eq!(focus(&harness).0, Some(Field::ServerPassword));
}

/// F72: Enter validates each form, except the "Identité" tab.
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
        crate::app::intent::SettingsTab::Profile,
    ));
    harness.intent(Intent::Edit(Field::IdentityPath, "/tmp/id.json".into()));
    assert!(
        harness
            .intent(Intent::Submit(Field::IdentityPath))
            .is_empty()
    );
}
