//! Connexion et authentification d'un client réel sur un serveur réel :
//! identité (F02, F03), pseudo unique (F04), mot de passe, TLS épinglé.

mod common;
mod support;

use std::sync::Arc;

use common::{Client, config, start_protected_server, start_server};
use disvoice_client_core::{ConnectError, Identity, ImportMode, KnownServers};
use disvoice_protocol::{DisconnectReason, ErrorCode, Role, ServerAccess, ServerMessage};
use disvoice_server::SystemClock;

#[tokio::test]
async fn client_connects_and_receives_welcome() {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config(""), data.path()).await;
    let client = Client::new();
    let connection = client
        .connect(server.local_addr(), "alice", None)
        .await
        .unwrap();
    let welcome = connection.welcome();
    assert_eq!(welcome.role, Role::Member);
    assert_eq!(welcome.server.name.as_str(), "Serveur de test");
    assert_eq!(welcome.server.access, ServerAccess::Public);
    assert_eq!(welcome.server.users.len(), 1);
    assert_eq!(welcome.server.users[0].user_id, welcome.user_id);
    connection.close().await.unwrap();
    server.shutdown().await;
}

/// Les connectés voient arriver et partir les autres (`user_connected`,
/// `user_disconnected`) ; à l'arrêt du serveur, chaque session reçoit
/// `disconnected` (`server_shutdown`).
#[tokio::test]
async fn arrivals_departures_and_shutdown_are_announced() {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config(""), data.path()).await;
    let mut alice = Client::new()
        .connect(server.local_addr(), "alice", None)
        .await
        .unwrap();
    let bob = Client::new()
        .connect(server.local_addr(), "bob", None)
        .await
        .unwrap();
    let bob_id = bob.welcome().user_id;
    let arrived = support::wait_for(&mut alice, |message| {
        matches!(message, ServerMessage::UserConnected { .. })
    })
    .await;
    let ServerMessage::UserConnected { user } = arrived else {
        unreachable!()
    };
    assert_eq!((user.user_id, user.nickname.as_str()), (bob_id, "bob"));
    assert_eq!(user.role, Role::Member);
    bob.close().await.unwrap();
    let left = ServerMessage::UserDisconnected { user_id: bob_id };
    support::wait_for(&mut alice, |message| *message == left).await;
    let stopping = tokio::spawn(server.shutdown());
    let notice = support::wait_for(&mut alice, |message| {
        matches!(message, ServerMessage::Disconnected { .. })
    })
    .await;
    assert_eq!(
        notice,
        ServerMessage::Disconnected {
            reason: DisconnectReason::ServerShutdown
        }
    );
    stopping.await.unwrap();
}

/// F02 : la même identité retrouve le même utilisateur à chaque connexion.
#[tokio::test]
async fn same_identity_gets_same_user_id() {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config(""), data.path()).await;
    let client = Client::new();
    let first = client
        .connect(server.local_addr(), "alice", None)
        .await
        .unwrap();
    let user_id = first.welcome().user_id;
    first.close().await.unwrap();
    let second = client
        .connect(server.local_addr(), "alice", None)
        .await
        .unwrap();
    assert_eq!(second.welcome().user_id, user_id);
    server.shutdown().await;
}

/// F03 : une identité exportée puis importée ailleurs garde son utilisateur.
#[tokio::test]
async fn imported_identity_keeps_its_user() {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config(""), data.path()).await;
    let original = Client::new();
    let first = original
        .connect(server.local_addr(), "alice", None)
        .await
        .unwrap();
    let user_id = first.welcome().user_id;
    first.close().await.unwrap();

    let backup = original.dir.path().join("sauvegarde.json");
    original.identity.export_to(&backup).unwrap();
    let mut other_machine = Client::new();
    other_machine.identity =
        Identity::import(&backup, other_machine.dir.path(), ImportMode::Replace).unwrap();
    let second = other_machine
        .connect(server.local_addr(), "alice", None)
        .await
        .unwrap();
    assert_eq!(second.welcome().user_id, user_id);
    server.shutdown().await;
}

/// F04 : un pseudo lié à une identité est refusé aux autres, même hors ligne.
#[tokio::test]
async fn nickname_of_another_identity_is_refused() {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config(""), data.path()).await;
    let alice = Client::new();
    alice
        .connect(server.local_addr(), "alice", None)
        .await
        .unwrap()
        .close()
        .await
        .unwrap();
    let impostor = Client::new();
    let error = impostor
        .connect(server.local_addr(), "ALICE", None)
        .await
        .err()
        .unwrap();
    assert!(
        matches!(error, ConnectError::Rejected(ErrorCode::NicknameTaken)),
        "{error:?}"
    );
    assert!(
        impostor
            .connect(server.local_addr(), "bob", None)
            .await
            .is_ok()
    );
    server.shutdown().await;
}

#[tokio::test]
async fn password_protected_server_checks_password() {
    let data = tempfile::tempdir().unwrap();
    let server = start_protected_server(config(""), data.path(), Arc::new(SystemClock)).await;
    let client = Client::new();
    // F66 : mot de passe absent et mot de passe faux sont distingués.
    for (given, expected) in [
        (None, ErrorCode::PasswordRequired),
        (Some("mauvais"), ErrorCode::WrongPassword),
    ] {
        let error = client
            .connect(server.local_addr(), "alice", given)
            .await
            .err()
            .unwrap();
        assert!(
            matches!(&error, ConnectError::Rejected(code) if *code == expected),
            "{error:?}"
        );
    }
    let connection = client
        .connect(server.local_addr(), "alice", Some("sésame"))
        .await
        .unwrap();
    assert_eq!(
        connection.welcome().server.access,
        ServerAccess::PasswordProtected
    );
    server.shutdown().await;
}

/// TLS : l'empreinte est épinglée à la première connexion ; un autre
/// certificat sur la même adresse est refusé avec une erreur distincte.
#[tokio::test]
async fn changed_certificate_is_detected() {
    let first_data = tempfile::tempdir().unwrap();
    let server = start_server(config(""), first_data.path()).await;
    let address = server.local_addr();
    let client = Client::new();
    let connection = client.connect(address, "alice", None).await.unwrap();
    assert_eq!(
        connection.certificate_fingerprint().to_string(),
        server.certificate_fingerprint()
    );
    let known = KnownServers::load(client.dir.path()).unwrap();
    assert_eq!(
        known.pinned(&common::address(address)),
        Some(connection.certificate_fingerprint())
    );
    connection.close().await.unwrap();
    server.shutdown().await;

    // Même adresse, autre dossier de données : nouveau certificat.
    let second_data = tempfile::tempdir().unwrap();
    let other = common::config_on_port(address.port(), "");
    let impostor = start_server(other, second_data.path()).await;
    let error = client.connect(address, "alice", None).await.err().unwrap();
    match error {
        ConnectError::CertificateChanged {
            expected,
            presented,
        } => {
            assert_eq!(
                expected.to_string(),
                known.pinned(&common::address(address)).unwrap().to_string()
            );
            assert_eq!(presented.to_string(), impostor.certificate_fingerprint());
        }
        other => panic!("CertificateChanged attendu, reçu {other:?}"),
    }
    impostor.shutdown().await;
}

/// Une deuxième connexion de la même identité remplace la première.
#[tokio::test]
async fn second_session_replaces_the_first() {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config(""), data.path()).await;
    let client = Client::new();
    let mut first = client
        .connect(server.local_addr(), "alice", None)
        .await
        .unwrap();
    let _second = client
        .connect(server.local_addr(), "alice", None)
        .await
        .unwrap();
    let message = first.next_message().await.unwrap();
    assert!(
        matches!(message, ServerMessage::Disconnected { .. }),
        "{message:?}"
    );
    server.shutdown().await;
}
