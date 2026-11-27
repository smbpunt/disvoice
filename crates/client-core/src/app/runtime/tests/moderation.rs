//! Rôles et réglages du serveur de bout en bout, vus depuis l'application
//! d'un membre : promotion puis rétrogradation, nom du serveur, mot de
//! passe, expulsion (tableau des rôles, F40) ; mot de passe redemandé sans
//! reconnexion automatique.

use std::time::Duration;

use disvoice_protocol::Role;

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
        MainView::Empty | MainView::Server(_) => None,
    }
}

fn password_asked(view: &AppView) -> bool {
    matches!(view.modal, Some(ModalView::Password(_)))
}

/// Le serveur demande désormais un mot de passe : il est redemandé, un
/// mauvais mot de passe ne relance aucune tentative, le bon reconnecte.
async fn password_is_asked_again(bob: &mut Client) {
    let view = bob.views.borrow().clone();
    let MainView::Offline(offline) = &view.main else {
        panic!("serveur hors ligne attendu");
    };
    bob.send(Intent::Reconnect(offline.server));
    bob.wait("mot de passe demandé", password_asked).await;
    bob.send(Intent::Edit(Field::PromptPassword, "faux".into()));
    bob.send(Intent::ConfirmPassword);
    bob.wait("mot de passe redemandé après refus", |view| {
        password_asked(view) && offline_status(view) == Some("Mot de passe du serveur incorrect")
    })
    .await;
    // Reconnexion automatique toutes les 100 à 500 ms dans ces tests : en
    // 1,5 s, au moins trois relances auraient porté les échecs de cette IP
    // à cinq, et le serveur refuserait ensuite le bon mot de passe
    // (`too_many_attempts`). Le retour de Bob prouve qu'il n'y en a pas eu.
    tokio::time::sleep(Duration::from_millis(1500)).await;
    let view = bob.views.borrow().clone();
    assert!(password_asked(&view), "{view:#?}");
    assert_eq!(
        offline_status(&view),
        Some("Mot de passe du serveur incorrect")
    );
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

    alice.shutdown().await;
    bob.shutdown().await;
    server.shutdown().await;
}
