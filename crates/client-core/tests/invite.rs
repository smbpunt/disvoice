//! Lien d'invitation contre un vrai serveur (F105, F107) : le serveur
//! est ajouté avec l'empreinte du lien épinglée, le même lien le rouvre,
//! et une empreinte différente déclenche l'alerte sans jamais remplacer
//! celle connue.

#![cfg(feature = "audio")]

mod common;

use common::{app, free_port, server, shown_server, wait};
use disvoice_client_core::app::{Field, Intent, ModalView};
use disvoice_client_core::{KnownServers, ServerAddress, ServerList};

/// Lien d'invitation du serveur de test, avec cette empreinte.
fn invite(port: u16, fingerprint: &str) -> String {
    format!("disvoice://127.0.0.1:{port}?fp={fingerprint}")
}

/// F105, F107 : un lien cliqué préremplit l'ajout ; validé, le serveur est
/// ajouté sans alerte et l'empreinte du lien est épinglée. Le même lien
/// rouvre ensuite le serveur ; un lien avec une autre empreinte ouvre
/// l'alerte et l'empreinte connue reste.
#[tokio::test]
async fn an_invite_link_adds_the_server_pinned_and_never_replaces_the_pin() {
    let port = free_port();
    let data = tempfile::tempdir().expect("dossier temporaire");
    let running = server(port, data.path()).await;
    let fingerprint = running.certificate_fingerprint().to_owned();
    let dir = tempfile::tempdir().expect("dossier temporaire");
    let app = app(dir.path()).await;
    let mut views = app.views();

    app.send(Intent::OpenInvite(invite(port, &fingerprint)));
    let view = wait(
        &mut views,
        "ajout prérempli",
        |view| matches!(&view.modal, Some(ModalView::AddServer(form)) if form.invite.is_some()),
    )
    .await;
    let Some(ModalView::AddServer(form)) = &view.modal else {
        unreachable!("formulaire vérifié par l'attente");
    };
    assert_eq!(
        form.invite
            .as_ref()
            .map(|invite| invite.fingerprint.as_str()),
        Some(fingerprint.as_str())
    );
    assert_eq!(form.host.text, "127.0.0.1");
    app.send(Intent::Edit(Field::Nickname, "alice".into()));
    app.send(Intent::ConfirmAddServer);
    let view = wait(&mut views, "serveur ajouté", |view| {
        shown_server(view).is_some()
    })
    .await;
    assert!(view.modal.is_none(), "aucune alerte : {:?}", view.modal);
    let expected = invite(port, &fingerprint);
    assert_eq!(
        shown_server(&view).and_then(|server| server.invite.as_deref()),
        Some(expected.as_str())
    );

    // Même lien : le serveur est rouvert, rien d'autre.
    app.send(Intent::OpenInvite(expected.clone()));
    let other = "ab".repeat(32);
    app.send(Intent::OpenInvite(invite(port, &other)));
    let view = wait(&mut views, "alerte du lien", |view| {
        matches!(view.modal, Some(ModalView::InviteMismatch(_)))
    })
    .await;
    let Some(ModalView::InviteMismatch(alert)) = &view.modal else {
        unreachable!("alerte vérifiée par l'attente");
    };
    assert_eq!((&alert.expected, &alert.presented), (&fingerprint, &other));
    app.send(Intent::Cancel);
    wait(&mut views, "alerte fermée", |view| view.modal.is_none()).await;

    app.shutdown().await;
    let known = KnownServers::load(dir.path()).expect("serveurs connus");
    let address = ServerAddress::new("127.0.0.1", port).expect("adresse");
    assert_eq!(
        known.pinned(&address).map(|pin| pin.to_string()),
        Some(fingerprint)
    );
    running.shutdown().await;
}

/// F107 : un lien dont l'empreinte n'est pas celle du serveur déclenche
/// l'alerte d'empreinte ; refusé, rien n'est ajouté ni épinglé.
#[tokio::test]
async fn an_invite_link_with_the_wrong_fingerprint_raises_the_alert() {
    let port = free_port();
    let data = tempfile::tempdir().expect("dossier temporaire");
    let running = server(port, data.path()).await;
    let real = running.certificate_fingerprint().to_owned();
    let dir = tempfile::tempdir().expect("dossier temporaire");
    let app = app(dir.path()).await;
    let mut views = app.views();

    let wrong = "cd".repeat(32);
    app.send(Intent::OpenInvite(invite(port, &wrong)));
    app.send(Intent::Edit(Field::Nickname, "alice".into()));
    app.send(Intent::ConfirmAddServer);
    let view = wait(&mut views, "alerte d'empreinte", |view| {
        matches!(view.modal, Some(ModalView::Fingerprint(_)))
    })
    .await;
    let Some(ModalView::Fingerprint(alert)) = &view.modal else {
        unreachable!("alerte vérifiée par l'attente");
    };
    assert_eq!((&alert.expected, &alert.presented), (&wrong, &real));
    app.send(Intent::RejectCertificate);
    let view = wait(
        &mut views,
        "ajout refusé",
        |view| matches!(&view.modal, Some(ModalView::AddServer(form)) if form.error.is_some()),
    )
    .await;
    assert!(view.servers.is_empty());

    app.shutdown().await;
    let known = KnownServers::load(dir.path()).expect("serveurs connus");
    let address = ServerAddress::new("127.0.0.1", port).expect("adresse");
    assert_eq!(known.pinned(&address), None);
    assert!(
        ServerList::load(dir.path())
            .expect("liste des serveurs")
            .iter()
            .next()
            .is_none()
    );
    running.shutdown().await;
}
