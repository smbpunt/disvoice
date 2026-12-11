//! Limits of the file transport against a real server: transfers at once
//! per session, and refused tokens counted by the per-IP limit.

mod common;
mod files_common;
mod raw_common;

use std::time::Duration;

use common::{Client, config, start_server};
use disvoice_protocol::{ErrorCode, FileToken};
use files_common::{Session, file, get};
use tokio::io::AsyncWriteExt;

const CHANNELS: &str = "[[channels]]\nname = \"général\"\ntype = \"text\"\n";

/// Status of `GET /files/1` once it differs from what it was, within 1 s.
async fn status_becomes(address: std::net::SocketAddr, session: &Session, wanted: u16) -> u16 {
    let mut status = 0;
    for _ in 0..50 {
        status = get(address, Some(&session.token), "/files/1").await.status;
        if status == wanted {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    status
}

/// T76: 4 transfers at once per session, `503` beyond; a fifth passes once
/// one has ended.
#[tokio::test]
async fn four_transfers_at_once_per_session() {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config(CHANNELS), data.path()).await;
    let address = server.local_addr();
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let general = alice.channel("général");
    let auth = files_common::bearer(Some(&alice.token));
    let mut open = Vec::new();
    for _ in 0..4 {
        let upload = alice.begin(general, file("a.bin", 10)).await.unwrap();
        let mut stream = raw_common::tls(address).await;
        let head = format!(
            "PUT /uploads/{upload} HTTP/1.1\r\nHost: t\r\n{auth}Content-Length: 10\r\n\r\nabc"
        );
        stream.write_all(head.as_bytes()).await.unwrap();
        stream.flush().await.unwrap();
        open.push(stream);
    }
    // Once the server took the four slots.
    assert_eq!(status_becomes(address, &alice, 503).await, 503);
    drop(open);
    assert_eq!(status_becomes(address, &alice, 404).await, 404);
    server.shutdown().await;
}

/// `docs/PROTOCOL.md`: a refused token counts as a failure for the per-IP
/// limit; a blocked address gets `429` on a file request, and its WebSocket
/// receives `too_many_attempts`.
#[tokio::test]
async fn refused_tokens_block_the_address() {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config(CHANNELS), data.path()).await;
    let address = server.local_addr();
    let forged = FileToken::from_bytes([9; 32]);
    for _ in 0..5 {
        assert_eq!(get(address, Some(&forged), "/files/1").await.status, 401);
    }
    let blocked = get(address, Some(&forged), "/files/1").await;
    assert_eq!(blocked.status, 429);
    let refused = Client::new().connect(address, "alice", None).await;
    assert!(
        matches!(
            refused,
            Err(disvoice_client_core::ConnectError::Rejected(
                ErrorCode::TooManyAttempts { .. }
            ))
        ),
        "{:?}",
        refused.err()
    );
    server.shutdown().await;
}
