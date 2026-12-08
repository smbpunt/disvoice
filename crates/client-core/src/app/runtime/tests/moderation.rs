//! Rôles et réglages du serveur de bout en bout, vus depuis l'application
//! d'un membre : promotion puis rétrogradation, nom du serveur, mot de
//! passe, expulsion (tableau des rôles, F40) ; serveur protégé sans mot de
//! passe saisi (F66) ; mot de passe redemandé sans reconnexion
//! automatique.

use std::time::Duration;

use disvoice_protocol::Role;
use disvoice_server::RunningServer;

use super::admin::{admin_view, member_id, redeem};
use super::{Client, server, shown};
use crate::app::intent::{AdminIntent, Field, Intent};
use crate::app::view::{AppView, MainView, ModalView};

/// Bob voit son rôle changer : menu d'administration puis plus rien.
async fn promote_then_demote(alice: &mut Client, bob: &mut Client) {
    let bob_id = member_id(alice, "bob").await;
    alice.send(Intent::Admin(AdminIntent::SetRole(bob_id, Role::Admin)));
    bob.wait("Bob promu admin", |view| {
        shown(view).is_some_and(|server| server.admin)
    })
    .await;
    alice.send(Intent::Admin(AdminIntent::SetRole(bob_id, Role::Member)));
    bob.wait("Bob rétrogradé", |view| {
        shown(view).is_some_and(|server| !server.admin)
    })
    .await;
}

/// Nouveau nom vu par Bob ; mot de passe posé sans couper sa session.
async fn rename_and_protect(alice: &mut Client, bob: &mut Client) {
    alice.send(Intent::Edit(Field::ServerName, "Repaire".into()));
    alice.send(Intent::Admin(AdminIntent::RenameServer));
    bob.wait("nom changé chez Bob", |view| {
        shown(view).is_some_and(|server| server.name == "Repaire")
            && view.servers.iter().any(|item| item.name == "Repaire")
    })
    .await;
    alice.send(Intent::Edit(Field::ServerPassword, "sésame".into()));
    alice.send(Intent::Admin(AdminIntent::SetPassword));
    alice
        .wait("serveur protégé", |view| {
            admin_view(view).is_some_and(|admin| admin.access.contains("mot de passe"))
        })
        .await;
    let view = bob.views.borrow().clone();
    assert!(shown(&view).is_some_and(|server| server.banner.is_none()));
}

/// Bob est expulsé : il le lit, sans reconnexion automatique.
async fn kick_bob(alice: &mut Client, bob: &mut Client) {
    let bob_id = member_id(alice, "bob").await;
    alice.send(Intent::Admin(AdminIntent::Kick(bob_id)));
    alice.send(Intent::Admin(AdminIntent::Confirm));
    bob.wait("Bob expulsé", |view| {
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

/// Raison affichée par la fenêtre de mot de passe.
fn prompt_reason(view: &AppView) -> Option<&str> {
    match &view.modal {
        Some(ModalView::Password(prompt)) => Some(&prompt.reason),
        _ => None,
    }
}

/// Erreur du formulaire d'ajout.
fn form_error(view: &AppView) -> Option<&str> {
    match &view.modal {
        Some(ModalView::AddServer(form)) => form.error.as_deref(),
        _ => None,
    }
}

const MISSING: &str = "Serveur protégé par mot de passe. Veuillez le saisir.";
const WRONG: &str = "Mot de passe du serveur incorrect";

/// F66 : Carol ajoute le serveur protégé sans mot de passe, puis avec un
/// faux : chaque cas a son message.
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

/// Le serveur demande désormais un mot de passe : il est redemandé (F66),
/// un mauvais mot de passe ne relance aucune tentative, le bon reconnecte.
async fn password_is_asked_again(bob: &mut Client) {
    let view = bob.views.borrow().clone();
    let MainView::Offline(offline) = &view.main else {
        panic!("serveur hors ligne attendu");
    };
    bob.send(Intent::Reconnect(offline.server));
    bob.wait("mot de passe demandé, sans en avoir saisi", |view| {
        prompt_reason(view) == Some(MISSING) && offline_status(view) == Some(MISSING)
    })
    .await;
    bob.send(Intent::Edit(Field::PromptPassword, "faux".into()));
    bob.send(Intent::ConfirmPassword);
    bob.wait("mot de passe redemandé après refus", |view| {
        prompt_reason(view) == Some(WRONG) && offline_status(view) == Some(WRONG)
    })
    .await;
    // Reconnexion automatique toutes les 100 à 500 ms dans ces tests : en
    // 1,5 s, au moins trois relances auraient porté les échecs de cette IP
    // à cinq, et le serveur refuserait ensuite le bon mot de passe
    // (`too_many_attempts`). Le retour de Bob prouve qu'il n'y en a pas eu.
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
    let token = server.admin_token().expect("jeton du premier démarrage");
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
