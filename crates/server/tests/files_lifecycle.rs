//! Life of the uploads against a real server (F233): 10 pending at most per
//! session, erased after 10 minutes (test clock), at the end of the session,
//! by `cancel_upload` (which cuts the transfer in progress), and at startup.

mod common;
mod files_common;
mod raw_common;

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use common::{Client, config, start_server, start_server_with_clock};
use disvoice_protocol::{
    ClientMessage, ErrorCode, FileRequest, MAX_PENDING_UPLOADS, Timestamp, UPLOAD_TTL_SECS,
};
use disvoice_server::ManualClock;
use files_common::{Session, file, put, stored_files};
use tokio::io::AsyncWriteExt;

const CHANNELS: &str = "[[channels]]\nname = \"général\"\ntype = \"text\"\n";

/// Contents stored in the data folder.
fn stored_contents(data: &Path) -> Vec<Vec<u8>> {
    let shards = std::fs::read_dir(data.join("files")).unwrap().flatten();
    shards
        .filter(|shard| shard.file_name().len() == 2)
        .flat_map(|shard| std::fs::read_dir(shard.path()).unwrap().flatten())
        .map(|file| std::fs::read(file.path()).unwrap())
        .collect()
}

/// F233: the 11th pending upload of a session is refused; another session
/// has its own 10.
#[tokio::test]
async fn ten_uploads_wait_at_most() {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config(CHANNELS), data.path()).await;
    let address = server.local_addr();
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let general = alice.channel("général");
    for _ in 0..MAX_PENDING_UPLOADS {
        assert!(alice.begin(general, file("a", 1)).await.is_ok());
    }
    let eleventh = alice.begin(general, file("a", 1)).await;
    assert_eq!(eleventh, Err(ErrorCode::TooManyUploads));
    let mut bob = Session::open(address, &Client::new(), "bob").await;
    assert!(bob.begin(general, file("b", 1)).await.is_ok());
    server.shutdown().await;
}

/// F233: an upload attached to nothing is erased after 10 minutes, its
/// received bytes with it; just before, it is still there.
#[tokio::test]
async fn an_abandoned_upload_is_erased_after_ten_minutes() {
    let data = tempfile::tempdir().unwrap();
    let clock = Arc::new(ManualClock::new(Timestamp(1_000_000)));
    let server = start_server_with_clock(config(CHANNELS), data.path(), clock.clone()).await;
    let address = server.local_addr();
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let general = alice.channel("général");
    let kept = alice.upload(address, general, "a.txt", b"garde").await;
    let abandoned = alice.upload(address, general, "b.txt", b"perdu").await;
    assert_eq!(stored_files(data.path()), 2);
    let ttl = i64::try_from(UPLOAD_TTL_SECS).unwrap();
    clock.advance_seconds(ttl - 1);
    // Sweeps the expired uploads: none yet.
    alice.begin(general, file("c", 1)).await.unwrap();
    alice.send(general, None, &[kept]).await.unwrap();
    clock.advance_seconds(1);
    alice.begin(general, file("d", 1)).await.unwrap();
    assert_eq!(
        alice.send(general, None, &[abandoned]).await,
        Err(ErrorCode::UnknownUpload)
    );
    assert_eq!(stored_files(data.path()), 1, "only the sent file stays");
    server.shutdown().await;
}

/// F233: the 10 minutes are read when the upload is used, without waiting
/// for a sweep: attached just before, refused just after, its part too.
#[tokio::test]
async fn an_expired_upload_is_refused_before_the_sweep() {
    let data = tempfile::tempdir().unwrap();
    let clock = Arc::new(ManualClock::new(Timestamp(1_000_000)));
    let server = start_server_with_clock(config(CHANNELS), data.path(), clock.clone()).await;
    let address = server.local_addr();
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let general = alice.channel("général");
    let kept = alice.upload(address, general, "a.txt", b"garde").await;
    let late = alice.upload(address, general, "b.txt", b"tard").await;
    let unsent = alice.begin(general, file("c.txt", 3)).await.unwrap();
    let ttl = i64::try_from(UPLOAD_TTL_SECS).unwrap();
    clock.advance_seconds(ttl - 1);
    assert!(alice.send(general, None, &[kept]).await.is_ok());
    clock.advance_seconds(1);
    let refused = alice.send(general, None, &[late]).await;
    assert_eq!(refused, Err(ErrorCode::UnknownUpload));
    let path = format!("/uploads/{unsent}");
    assert_eq!(
        put(address, Some(&alice.token), &path, b"abc").await.status,
        404
    );
    server.shutdown().await;
}

/// F233: the uploads of a closed session are erased with what they hold.
#[tokio::test]
async fn the_uploads_of_a_closed_session_are_erased() {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config(CHANNELS), data.path()).await;
    let address = server.local_addr();
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let general = alice.channel("général");
    alice.upload(address, general, "a.txt", b"abc").await;
    assert_eq!(stored_files(data.path()), 1);
    drop(alice);
    let mut left = 1;
    for _ in 0..100 {
        left = stored_files(data.path());
        if left == 0 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(left, 0);
    server.shutdown().await;
}

/// F233: `cancel_upload` cuts the `PUT` in progress at once, nothing is kept,
/// and an unknown upload is accepted without effect.
#[tokio::test]
async fn cancelling_cuts_the_transfer_in_progress() {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config(CHANNELS), data.path()).await;
    let address = server.local_addr();
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let general = alice.channel("général");
    let upload = alice
        .begin(general, file("gros.bin", 1_000_000))
        .await
        .unwrap();
    let mut stream = raw_common::tls(address).await;
    let head = format!(
        "PUT /uploads/{upload} HTTP/1.1\r\nHost: t\r\n{}Content-Length: 1000000\r\n\r\n",
        files_common::bearer(Some(&alice.token))
    );
    stream.write_all(head.as_bytes()).await.unwrap();
    stream.write_all(&[1; 100_000]).await.unwrap();
    stream.flush().await.unwrap();
    // A part in progress answers 409 before its length is checked (413).
    let path = format!("/uploads/{upload}");
    let mut status = 0;
    for _ in 0..100 {
        status = put(address, Some(&alice.token), &path, &[1]).await.status;
        if status == 409 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert_eq!(status, 409, "transfer in progress");
    let cancel = ClientMessage::Files(FileRequest::CancelUpload { upload_id: upload });
    assert_eq!(alice.ask(cancel.clone()).await.0, Ok(()));
    // The server closes the connection without waiting for the rest.
    let mut rest = Vec::new();
    let closed = tokio::time::timeout(Duration::from_secs(5), async {
        use tokio::io::AsyncReadExt;
        let _ = stream.read_to_end(&mut rest).await;
    });
    assert!(closed.await.is_ok(), "transfer cut within 5 s");
    assert!(rest.is_empty(), "no answer to a cut transfer");
    assert_eq!(stored_files(data.path()), 0);
    assert_eq!(
        put(address, Some(&alice.token), &path, &[1; 10])
            .await
            .status,
        404
    );
    assert_eq!(alice.ask(cancel).await.0, Ok(()), "unknown: without effect");
    server.shutdown().await;
}

/// No upload survives a stop; a content on the disk that the database does
/// not know is erased at startup.
#[tokio::test]
async fn a_restart_erases_what_nothing_references() {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config(CHANNELS), data.path()).await;
    let address = server.local_addr();
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let general = alice.channel("général");
    let sent = alice.upload(address, general, "a.txt", b"garde").await;
    alice.send(general, None, &[sent]).await.unwrap();
    alice.upload(address, general, "b.txt", b"en attente").await;
    server.shutdown().await;
    // The session of alice may still be ending: whether "b.txt" is there or
    // not says nothing yet.
    let shard = data.path().join("files").join("ab");
    std::fs::create_dir_all(&shard).unwrap();
    let orphan = shard.join("ab".repeat(32));
    std::fs::write(&orphan, b"orphelin").unwrap();
    assert!(orphan.exists());
    let server = start_server(config(CHANNELS), data.path()).await;
    assert!(!orphan.exists());
    assert_eq!(
        stored_contents(data.path()),
        [b"garde"],
        "only the file of the message stays"
    );
    server.shutdown().await;
}
