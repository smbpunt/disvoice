//! Server roles and settings end to end, seen from a member's
//! application: promotion then demotion, server name, password,
//! kick (role table, F40); server protected with no password typed
//! (F66); password asked again without automatic
//! reconnection.

use std::time::Duration;

use disvoice_protocol::Role;
use disvoice_server::RunningServer;

use super::admin::{admin_view, member_id, redeem};
use super::{Client, server, shown};
use crate::app::inline_edit::EditTarget;
use crate::app::intent::{
    AdminIntent, AdminMemberIntent, AdminServerIntent, AdminTab, Field, GestureIntent, Intent,
};
use crate::app::view::{AppView, MainView, ModalView};

/// Bob sees his role change: admin menu then nothing.
async fn promote_then_demote(alice: &mut Client, bob: &mut Client) {
    let bob_id = member_id(alice, "bob").await;
    alice.send(Intent::Admin(AdminIntent::Members(
        AdminMemberIntent::SetRole(bob_id, Role::Admin),
    )));
    bob.wait("Bob promu admin", |view| {
        shown(view).is_some_and(|server| server.admin)
    })
    .await;
    alice.send(Intent::Admin(AdminIntent::Members(
        AdminMemberIntent::SetRole(bob_id, Role::Member),
    )));
    bob.wait("Bob demoted", |view| {
        shown(view).is_some_and(|server| !server.admin)
    })
    .await;
}

/// New name seen by Bob; password set without cutting his session.
async fn rename_and_protect(alice: &mut Client, bob: &mut Client) {
    alice.send(Intent::Admin(AdminIntent::ShowTab(AdminTab::Server)));
    let server = shown(&alice.views.borrow()).map(|server| server.id);
    let edit = EditTarget::ServerName(server.expect("server displayed"));
    alice.send(Intent::Gesture(GestureIntent::EditName(edit)));
    alice.send(Intent::Edit(Field::Rename, "Repaire".into()));
    alice.send(Intent::Submit(Field::Rename));
    bob.wait("name changed at Bob's", |view| {
        shown(view).is_some_and(|server| server.name == "Repaire")
            && view.servers.iter().any(|item| item.name == "Repaire")
    })
    .await;
    alice.send(Intent::Edit(Field::ServerPassword, "sésame".into()));
    alice.send(Intent::Admin(AdminIntent::Server(
        AdminServerIntent::SetPassword,
    )));
    alice
        .wait("server protected", |view| {
            admin_view(view).is_some_and(|admin| admin.server.access.contains("mot de passe"))
        })
        .await;
    let view = bob.views.borrow().clone();
    assert!(shown(&view).is_some_and(|server| server.banner.is_none()));
}

/// Bob is kicked: he reads it, without automatic reconnection.
async fn kick_bob(alice: &mut Client, bob: &mut Client) {
    let bob_id = member_id(alice, "bob").await;
    alice.send(Intent::Admin(AdminIntent::Members(
        AdminMemberIntent::Kick(bob_id),
    )));
    alice.send(Intent::Admin(AdminIntent::Confirm));
    bob.wait("Bob kicked", |view| {
        offline_status(view) == Some("Expulsé par un admin")
    })
    .await;
}

fn offline_status(view: &AppView) -> Option<&str> {
    match &view.main {
        MainView::Offline(offline) => Some(&offline.status),
        MainView::Empty | MainView::Home(_) | MainView::Servers(_) | MainView::Server(_) => None,
    }
}

fn password_asked(view: &AppView) -> bool {
    matches!(view.modal, Some(ModalView::Password(_)))
}

/// Reason displayed by the password window.
fn prompt_reason(view: &AppView) -> Option<&str> {
    match &view.modal {
        Some(ModalView::Password(prompt)) => Some(&prompt.reason),
        _ => None,
    }
}

/// Add form error.
fn form_error(view: &AppView) -> Option<&str> {
    match &view.modal {
        Some(ModalView::AddServer(form)) => form.error.as_deref(),
        _ => None,
    }
}

const MISSING: &str = "Serveur protégé par mot de passe. Veuillez le saisir.";
const WRONG: &str = "Mot de passe du serveur incorrect";

/// F66: Carol adds the protected server without a password, then with a
/// wrong one: each case has its message.
async fn add_protected_server(server: &RunningServer) {
    let mut carol = Client::launch().await;
    carol.send(Intent::OpenAddServer);
    carol.send(Intent::Edit(Field::Host, "127.0.0.1".into()));
    let port = server.local_addr().port().to_string();
    carol.send(Intent::Edit(Field::Port, port));
    carol.send(Intent::Edit(Field::Nickname, "carol".into()));
    carol.send(Intent::ConfirmAddServer);
    carol
        .wait("mot de passe absent", |view| {
            form_error(view) == Some(MISSING)
        })
        .await;
    carol.send(Intent::Edit(Field::Password, "faux".into()));
    carol.send(Intent::Submit(Field::Password));
    carol
        .wait("mot de passe faux", |view| form_error(view) == Some(WRONG))
        .await;
    carol.shutdown().await;
}

/// The server now requires a password: it is asked again (F66),
/// a wrong password triggers no attempt, the right one reconnects.
async fn password_is_asked_again(bob: &mut Client) {
    let view = bob.views.borrow().clone();
    let MainView::Offline(offline) = &view.main else {
        panic!("serveur hors ligne attendu");
    };
    bob.send(Intent::Reconnect(offline.server));
    bob.wait("password asked, without having typed one", |view| {
        prompt_reason(view) == Some(MISSING) && offline_status(view) == Some(MISSING)
    })
    .await;
    bob.send(Intent::Edit(Field::PromptPassword, "faux".into()));
    bob.send(Intent::ConfirmPassword);
    bob.wait("password asked again after refusal", |view| {
        prompt_reason(view) == Some(WRONG) && offline_status(view) == Some(WRONG)
    })
    .await;
    // Automatic reconnection every 100 to 500 ms in these tests: in
    // 1.5 s, at least three retries would have brought this IP's failures
    // to five, and the server would then refuse the right password
    // (`too_many_attempts`). Bob's return proves there were none.
    tokio::time::sleep(Duration::from_millis(1500)).await;
    let view = bob.views.borrow().clone();
    assert!(password_asked(&view), "{view:#?}");
    assert_eq!(offline_status(&view), Some(WRONG));
    bob.send(Intent::Edit(Field::PromptPassword, "sésame".into()));
    bob.send(Intent::ConfirmPassword);
    bob.wait("Bob de retour", |view| {
        view.modal.is_none()
            && shown(view).is_some_and(|server| server.name == "Repaire" && server.banner.is_none())
    })
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn roles_server_settings_and_kick_seen_from_the_app() {
    let data = tempfile::tempdir().expect("dossier temporaire");
    let server = server(data.path()).await;
    let token = server.admin_token().expect("first-start token");
    let mut alice = Client::launch().await;
    let mut bob = Client::launch().await;
    alice.add_server(&server, "alice").await;
    bob.add_server(&server, "bob").await;
    redeem(&mut alice, &token.to_hex()).await;

    promote_then_demote(&mut alice, &mut bob).await;
    rename_and_protect(&mut alice, &mut bob).await;
    kick_bob(&mut alice, &mut bob).await;
    password_is_asked_again(&mut bob).await;
    add_protected_server(&server).await;

    alice.shutdown().await;
    bob.shutdown().await;
    server.shutdown().await;
}
