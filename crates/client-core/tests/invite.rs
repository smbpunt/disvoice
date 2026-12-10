//! Invitation link against a real server (F105, F107): the server
//! is added with the link's fingerprint pinned, the same link reopens it,
//! and a different fingerprint triggers the alert without ever replacing
//! the known one.

#![cfg(feature = "audio")]

mod common;

use common::{app, free_port, server, shown_server, wait};
use disvoice_client_core::app::{Field, Intent, ModalView};
use disvoice_client_core::{KnownServers, ServerAddress, ServerList};

/// Invitation link of the test server, with this fingerprint.
fn invite(port: u16, fingerprint: &str) -> String {
    format!("disvoice://127.0.0.1:{port}?fp={fingerprint}")
}

/// F105, F107: a clicked link prefills the add form; validated, the server is
/// added without alert and the link's fingerprint is pinned. The same link
/// then reopens the server; a link with another fingerprint opens
/// the alert and the known fingerprint stays.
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
        "prefilled add",
        |view| matches!(&view.modal, Some(ModalView::AddServer(form)) if form.invite.is_some()),
    )
    .await;
    let Some(ModalView::AddServer(form)) = &view.modal else {
        unreachable!("form checked by the wait");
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
    let view = wait(&mut views, "server added", |view| {
        shown_server(view).is_some()
    })
    .await;
    assert!(view.modal.is_none(), "aucune alerte : {:?}", view.modal);
    let expected = invite(port, &fingerprint);
    assert_eq!(
        shown_server(&view).and_then(|server| server.invite.as_deref()),
        Some(expected.as_str())
    );

    // Same link: the server is reopened, nothing else.
    app.send(Intent::OpenInvite(expected.clone()));
    let other = "ab".repeat(32);
    app.send(Intent::OpenInvite(invite(port, &other)));
    let view = wait(&mut views, "link alert", |view| {
        matches!(view.modal, Some(ModalView::InviteMismatch(_)))
    })
    .await;
    let Some(ModalView::InviteMismatch(alert)) = &view.modal else {
        unreachable!("alert checked by the wait");
    };
    assert_eq!((&alert.expected, &alert.presented), (&fingerprint, &other));
    app.send(Intent::Cancel);
    wait(&mut views, "alert closed", |view| view.modal.is_none()).await;

    app.shutdown().await;
    let known = KnownServers::load(dir.path()).expect("serveurs connus");
    let address = ServerAddress::new("127.0.0.1", port).expect("adresse");
    assert_eq!(
        known.pinned(&address).map(|pin| pin.to_string()),
        Some(fingerprint)
    );
    running.shutdown().await;
}

/// F107: a link whose fingerprint is not the server's triggers
/// the fingerprint alert; refused, nothing is added or pinned.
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
    let view = wait(&mut views, "fingerprint alert", |view| {
        matches!(view.modal, Some(ModalView::Fingerprint(_)))
    })
    .await;
    let Some(ModalView::Fingerprint(alert)) = &view.modal else {
        unreachable!("alert checked by the wait");
    };
    assert_eq!((&alert.expected, &alert.presented), (&wrong, &real));
    app.send(Intent::RejectCertificate);
    let view = wait(
        &mut views,
        "add refused",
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
            .expect("server list")
            .iter()
            .next()
            .is_none()
    );
    running.shutdown().await;
}
