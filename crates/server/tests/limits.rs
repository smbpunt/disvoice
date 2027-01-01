//! Server limits: connection attempts per IP, maximum number
//! of connected users and pace of the requests of a session.

mod common;

use std::sync::Arc;

use common::settings::OPEN_DEFAULTS;
use common::{Client, config, start_protected_server, start_server};
use disvoice_client_core::ConnectError;
use disvoice_protocol::{ErrorCode, Timestamp};
use disvoice_server::{ManualClock, SystemClock};

/// After 5 failures in one minute, the address is refused even with the right
/// password; one minute later, it can retry.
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

/// F67: presenting oneself without a password to a protected server is not an
/// intrusion attempt. Six attempts without a password do not block
/// the address; the right password then passes.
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

/// Attempts launched in parallel do not exceed the limit: each
/// `auth` is counted before the password verification.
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
            other => panic!("unexpected error: {other:?}"),
        }
    }
    assert!(wrong_password <= 5, "{wrong_password} password attempts");
    server.shutdown().await;
}

/// Beyond `max_users` sessions, new identities are refused.
#[tokio::test]
async fn max_users_is_enforced() {
    let data = tempfile::tempdir().unwrap();
    let limited = disvoice_server::Config::from_toml(&format!(
        "name = \"S\"\nmax_users = 2\n\
         [network]\nbind_address = \"127.0.0.1\"\nwebsocket_port = 0\naudio_port = 0\n{OPEN_DEFAULTS}",
    ))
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
    // A freed place becomes available again.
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

/// Anti-flooding: beyond a burst of 40 frames, a session is
/// brought down to 10 requests per second; all its requests are still served.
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
        alice.leave_voice().await.expect("request served");
    }
    // 20 requests beyond the burst, 100 ms apart.
    let elapsed = start.elapsed();
    assert!(
        elapsed >= std::time::Duration::from_millis(1800),
        "{elapsed:?}"
    );
    server.shutdown().await;
}
