//! Identity (F03) and first-start admin token (F42).

use disvoice_protocol::{ClientMessage, ErrorCode, Role, ServerMessage};

use super::{Harness, ME, user};
use crate::app::command::{Command, Purpose};
use crate::app::intent::{AdminIntent, Field, Intent, SettingsTab};
use crate::app::view::{IdentityView, ModalView, SettingsView, TokenView};
use crate::servers::{RequestError, ServerId};

fn identity(harness: &Harness) -> IdentityView {
    match harness.view().modal {
        Some(ModalView::Settings(settings)) => match *settings {
            SettingsView::Profile(view) => view.identity,
            other => panic!("identity tab expected, got {other:?}"),
        },
        other => panic!("settings page expected, got {other:?}"),
    }
}

/// Settings page open on the "Profile" tab (F63).
fn open_identity(harness: &mut Harness) {
    harness.intent(Intent::OpenSettings);
    harness.intent(Intent::ShowSettingsTab(SettingsTab::Profile));
}

fn token(harness: &Harness) -> TokenView {
    match harness.view().modal {
        Some(ModalView::AdminToken(view)) => view,
        other => panic!("token expected, got {other:?}"),
    }
}

/// F03: export to a file; import after a warning, which
/// redoes all the connections with the new identity.
#[test]
fn export_and_import_with_warning() {
    let mut harness = Harness::new();
    harness.connect(1, "Alpha", Role::Member);
    harness.model.public_key = "abcd".into();
    open_identity(&mut harness);
    // The "Profile" tab activates no field when it opens.
    assert_eq!(harness.view().focus, None);
    // Enter validates nothing: up to the user to choose the action.
    assert!(
        harness
            .intent(Intent::Submit(Field::IdentityPath))
            .is_empty()
    );
    assert_eq!(identity(&harness).public_key, "abcd");
    harness.intent(Intent::PathChosen("/tmp/moi.json".into()));
    assert_eq!(identity(&harness).path.text, "/tmp/moi.json");
    let commands = harness.intent(Intent::ExportIdentity);
    assert!(
        matches!(commands.as_slice(), [Command::ExportIdentity(path)] if path.ends_with("moi.json"))
    );
    assert!(identity(&harness).busy);
    harness
        .model
        .identity_finished(Ok("Identité exportée".into()));
    assert_eq!(
        identity(&harness).message.as_deref(),
        Some("Identité exportée")
    );

    assert!(harness.intent(Intent::ImportIdentity).is_empty());
    let warning = identity(&harness).confirm.expect("avertissement");
    assert!(warning.contains("remplacera votre identité actuelle"));
    let commands = harness.intent(Intent::ConfirmImport);
    assert!(matches!(commands.as_slice(), [Command::ImportIdentity(_)]));

    let commands = harness.model.identity_switched("ef01".into());
    assert!(matches!(commands.as_slice(), [Command::Connect { .. }]));
    assert!(harness.model.slots.is_empty());
    assert_eq!(harness.model.public_key, "ef01");
    harness
        .model
        .identity_finished(Ok("Identité importée".into()));

    harness.intent(Intent::Edit(Field::IdentityPath, "relatif.json".into()));
    harness.intent(Intent::ExportIdentity);
    assert!(identity(&harness).error.is_some());
}

/// F42: a member enters the token; refused, the error is readable;
/// accepted, the role changes and the administration menu appears.
#[test]
fn admin_token_makes_the_admin_menu_appear() {
    let mut harness = Harness::new();
    harness.connect(1, "Alpha", Role::Member);
    harness.intent(Intent::OpenAdminToken);
    harness.intent(Intent::Edit(Field::AdminToken, "pas un jeton".into()));
    assert!(harness.intent(Intent::RedeemToken).is_empty());
    assert!(token(&harness).error.is_some());
    let hex = "00112233445566778899aabbccddeeff";
    harness.intent(Intent::Edit(Field::AdminToken, hex.into()));
    let commands = harness.intent(Intent::Submit(Field::AdminToken));
    assert!(matches!(
        commands.as_slice(),
        [Command::Request {
            message: ClientMessage::RedeemAdminToken { .. },
            purpose: Purpose::Token,
            ..
        }]
    ));
    assert!(token(&harness).busy);
    harness.model.request_failed(
        ServerId(1),
        Purpose::Token,
        &RequestError::Rejected(ErrorCode::InvalidAdminToken),
    );
    assert_eq!(
        token(&harness).error.as_deref(),
        Some("Jeton invalide ou déjà utilisé")
    );

    harness.message(
        ServerId(1),
        ServerMessage::RoleChanged {
            user_id: user(ME),
            role: Role::Admin,
        },
    );
    assert!(harness.view().modal.is_none());
    assert!(harness.server_view().admin);
    harness.intent(Intent::Admin(AdminIntent::Open));
    assert!(matches!(harness.view().modal, Some(ModalView::Admin(_))));
}
