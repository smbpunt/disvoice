//! Limites du serveur : tentatives de connexion par IP, nombre maximum
//! d'utilisateurs connectés et cadence des requêtes d'une session.

mod common;

use std::sync::Arc;

use common::{Client, config, start_protected_server, start_server};
use disvoice_client_core::ConnectError;
use disvoice_protocol::{ErrorCode, Timestamp};
use disvoice_server::{ManualClock, SystemClock};

/// Après 5 échecs en une minute, l'adresse est refusée même avec le bon mot
/// de passe ; une minute plus tard, elle peut réessayer.
#[tokio::test]
async fn repeated_failures_block_the_ip_for_a_while() {
    let data = tempfile::tempdir().unwrap();
    let clock = Arc::new(ManualClock::new(Timestamp(1_800_000_000_000)));
    let server = start_protected_server(config(""), data.path(), clock.clone()).await;
    let client = Client::new();
    for _ in 0..5 {
        let error = client
            .connect(server.local_addr(), "alice", Some("faux"))
            .await
            .err()
            .unwrap();
        assert!(
            matches!(error, ConnectError::Rejected(ErrorCode::WrongPassword)),
            "{error:?}"
        );
    }
    let error = client
        .connect(server.local_addr(), "alice", Some("sésame"))
        .await
        .err()
        .unwrap();
    assert!(
        matches!(
            error,
            ConnectError::Rejected(ErrorCode::TooManyAttempts {
                retry_after_secs: 60
            })
        ),
        "{error:?}"
    );
    clock.advance_seconds(60);
    assert!(
        client
            .connect(server.local_addr(), "alice", Some("sésame"))
            .await
            .is_ok()
    );
    server.shutdown().await;
}

/// F67 : se présenter sans mot de passe à un serveur protégé n'est pas une
/// tentative d'intrusion. Six essais sans mot de passe ne bloquent pas
/// l'adresse ; le bon mot de passe passe ensuite.
#[tokio::test]
async fn auth_without_password_does_not_block_the_ip() {
    let data = tempfile::tempdir().unwrap();
    let server = start_protected_server(config(""), data.path(), Arc::new(SystemClock)).await;
    let client = Client::new();
    for _ in 0..6 {
        let error = client
            .connect(server.local_addr(), "alice", None)
            .await
            .err()
            .unwrap();
        assert!(
            matches!(error, ConnectError::Rejected(ErrorCode::PasswordRequired)),
            "{error:?}"
        );
    }
    assert!(
        client
            .connect(server.local_addr(), "alice", Some("sésame"))
            .await
            .is_ok()
    );
    server.shutdown().await;
}

/// Des tentatives lancées en parallèle ne dépassent pas la limite : chaque
/// `auth` est compté avant la vérification du mot de passe.
#[tokio::test]
async fn parallel_attempts_do_not_bypass_the_limit() {
    let data = tempfile::tempdir().unwrap();
    let server = start_protected_server(config(""), data.path(), Arc::new(SystemClock)).await;
    let address = server.local_addr();
    let attempts = (0..8).map(|_| {
        tokio::spawn(async move {
            let client = Client::new();
            client
                .connect(address, "alice", Some("faux"))
                .await
                .err()
                .unwrap()
        })
    });
    let mut wrong_password = 0;
    for attempt in attempts {
        match attempt.await.unwrap() {
            ConnectError::Rejected(ErrorCode::WrongPassword) => wrong_password += 1,
            ConnectError::Rejected(ErrorCode::TooManyAttempts { .. }) => {}
            other => panic!("erreur inattendue : {other:?}"),
        }
    }
    assert!(
        wrong_password <= 5,
        "{wrong_password} essais de mot de passe"
    );
    server.shutdown().await;
}

/// Au-delà de `max_users` sessions, les nouvelles identités sont refusées.
#[tokio::test]
async fn max_users_is_enforced() {
    let data = tempfile::tempdir().unwrap();
    let limited = disvoice_server::Config::from_toml(
        "name = \"S\"\nmax_users = 2\ndefault_bitrate_kbps = 64\n\
         [network]\nbind_address = \"127.0.0.1\"\nwebsocket_port = 0\naudio_port = 0\n",
    )
    .unwrap();
    let server = start_server(limited, data.path()).await;
    let alice = Client::new();
    let _a = alice
        .connect(server.local_addr(), "alice", None)
        .await
        .unwrap();
    let b = Client::new()
        .connect(server.local_addr(), "bob", None)
        .await
        .unwrap();
    let error = Client::new()
        .connect(server.local_addr(), "carol", None)
        .await
        .err()
        .unwrap();
    assert!(
        matches!(error, ConnectError::Rejected(ErrorCode::ServerFull)),
        "{error:?}"
    );
    // Une place libérée redevient disponible.
    b.close().await.unwrap();
    let mut admitted = false;
    for _ in 0..20 {
        if Client::new()
            .connect(server.local_addr(), "dave", None)
            .await
            .is_ok()
        {
            admitted = true;
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    assert!(admitted);
    server.shutdown().await;
}

/// Anti-inondation : au-delà d'une rafale de 40 trames, une session est
/// ramenée à 10 requêtes par seconde ; ses requêtes restent toutes servies.
#[tokio::test]
async fn a_flooding_session_is_slowed_down_not_refused() {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config(""), data.path()).await;
    let mut alice = Client::new()
        .connect(server.local_addr(), "alice", None)
        .await
        .unwrap();
    let start = std::time::Instant::now();
    for _ in 0..60 {
        alice.leave_voice().await.expect("requête servie");
    }
    // 20 requêtes au-delà de la rafale, à 100 ms d'écart.
    let elapsed = start.elapsed();
    assert!(
        elapsed >= std::time::Duration::from_millis(1800),
        "{elapsed:?}"
    );
    server.shutdown().await;
}
