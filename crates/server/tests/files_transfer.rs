//! HTTP transport of the files against a real server (F229 to F234): one
//! TLS port for the WebSocket and the files, a token per session, bodies
//! checked against the announced size, refusals of the transport.

mod common;
mod files_common;
mod raw_common;

use common::{Client, config, start_server};
use disvoice_protocol::{DEFAULT_MAX_FILE_BYTES, ErrorCode, FileId};
use files_common::{Session, exchange, file, get, image, put, stored_files};

const CHANNELS: &str = "[[channels]]\nname = \"général\"\ntype = \"text\"\n";

/// F229, F231, F232: a file sent then downloaded comes back identical, with
/// the headers that keep a browser from displaying it; the WebSocket of the
/// session lives on the same port meanwhile.
#[tokio::test]
async fn a_sent_file_downloads_identical() {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config(CHANNELS), data.path()).await;
    let address = server.local_addr();
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let general = alice.channel("général");
    let bytes: Vec<u8> = (0..200_000_u32).map(|i| (i % 251) as u8).collect();
    let upload = alice.upload(address, general, "notes.pdf", &bytes).await;
    let message = alice.send(general, None, &[upload]).await.unwrap();
    assert_eq!(message.content.as_text().unwrap().body(), None);
    let attachment = &message.content.attachments()[0];
    assert_eq!(attachment.name.as_str(), "notes.pdf");
    assert_eq!(attachment.size.get(), 200_000);
    let response = get(
        address,
        Some(&alice.token),
        &format!("/files/{}", attachment.id),
    )
    .await;
    assert_eq!(response.status, 200);
    assert_eq!(response.body, bytes);
    assert_eq!(response.header("content-length"), Some("200000"));
    assert_eq!(
        response.header("content-type"),
        Some("application/octet-stream")
    );
    assert_eq!(response.header("content-disposition"), Some("attachment"));
    assert_eq!(response.header("x-content-type-options"), Some("nosniff"));
    assert_eq!(response.header("cache-control"), Some("no-store"));
    assert_eq!(stored_files(data.path()), 1);
    // The WebSocket still answers on the same port.
    let (result, _) = alice
        .ask(disvoice_protocol::ClientMessage::Config(
            disvoice_protocol::ConfigRequest::GetConfig,
        ))
        .await;
    assert!(matches!(result, Err(ErrorCode::Forbidden)), "{result:?}");
    server.shutdown().await;
}

/// F239: an image comes with its thumbnail; both are needed before sending,
/// and both download.
#[tokio::test]
async fn an_image_needs_its_thumbnail() {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config(CHANNELS), data.path()).await;
    let address = server.local_addr();
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let general = alice.channel("général");
    let upload = alice
        .begin(general, image("photo.png", 6, 3))
        .await
        .unwrap();
    let token = Some(&alice.token);
    assert_eq!(
        put(address, token, &format!("/uploads/{upload}"), b"pixels")
            .await
            .status,
        204
    );
    let missing = alice.send(general, None, &[upload]).await.unwrap_err();
    assert_eq!(missing, ErrorCode::UploadIncomplete);
    let thumbnail = format!("/uploads/{upload}/thumbnail");
    assert_eq!(
        put(address, Some(&alice.token), &thumbnail, b"min")
            .await
            .status,
        204
    );
    // A part already received is refused.
    assert_eq!(
        put(address, Some(&alice.token), &thumbnail, b"min")
            .await
            .status,
        409
    );
    let message = alice.send(general, Some("vue"), &[upload]).await.unwrap();
    let id = message.content.attachments()[0].id;
    let token = Some(&alice.token);
    assert_eq!(
        get(address, token, &format!("/files/{id}")).await.body,
        b"pixels"
    );
    assert_eq!(
        get(address, token, &format!("/files/{id}/thumbnail"))
            .await
            .body,
        b"min"
    );
    server.shutdown().await;
}

/// F230: without a token, with an unknown one or with the token of a closed
/// session: `401`.
#[tokio::test]
async fn a_request_needs_the_token_of_an_open_session() {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config(CHANNELS), data.path()).await;
    let address = server.local_addr();
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let general = alice.channel("général");
    let upload = alice.upload(address, general, "a.txt", b"abc").await;
    let id = alice
        .send(general, None, &[upload])
        .await
        .unwrap()
        .content
        .attachments()[0]
        .id;
    let path = format!("/files/{id}");
    assert_eq!(get(address, None, &path).await.status, 401);
    let forged = disvoice_protocol::FileToken::from_bytes([7; 32]);
    assert_eq!(get(address, Some(&forged), &path).await.status, 401);
    let token = alice.token;
    assert_eq!(get(address, Some(&token), &path).await.status, 200);
    drop(alice);
    // The session closes on the server side shortly after.
    let mut status = 0;
    for _ in 0..50 {
        status = get(address, Some(&token), &path).await.status;
        if status == 401 {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    assert_eq!(status, 401);
    server.shutdown().await;
}

/// F234: exactly 10 MiB sent, received and downloaded whole; one byte more
/// refused with the limit.
#[tokio::test]
async fn the_maximum_size_is_10_mib() {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config(CHANNELS), data.path()).await;
    let address = server.local_addr();
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let general = alice.channel("général");
    let bytes: Vec<u8> = (0..DEFAULT_MAX_FILE_BYTES)
        .map(|i| (i % 253) as u8)
        .collect();
    let upload = alice.upload(address, general, "max.bin", &bytes).await;
    let sent = alice.send(general, None, &[upload]).await.unwrap();
    let id = sent.content.attachments()[0].id;
    let back = get(address, Some(&alice.token), &format!("/files/{id}")).await;
    assert!(back.body == bytes, "10 MiB back identical");
    let refused = alice
        .begin(general, file("big.bin", DEFAULT_MAX_FILE_BYTES + 1))
        .await;
    let Err(ErrorCode::FileTooLarge { max_bytes }) = refused else {
        panic!("file_too_large expected, got {refused:?}");
    };
    assert_eq!(max_bytes.get(), DEFAULT_MAX_FILE_BYTES);
    server.shutdown().await;
}

/// F233: a length other than announced is refused before the body; a body
/// that ends early or goes on beyond its length leaves nothing, and the part
/// can be sent again.
#[tokio::test]
async fn a_body_must_match_the_announced_size() {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config(CHANNELS), data.path()).await;
    let address = server.local_addr();
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let general = alice.channel("général");
    let upload = alice.begin(general, file("a.txt", 5)).await.unwrap();
    let path = format!("/uploads/{upload}");
    let token = alice.token.encode();
    let head = |length: usize| {
        format!(
            "PUT {path} HTTP/1.1\r\nHost: t\r\nAuthorization: Bearer {token}\r\nContent-Length: {length}\r\n\r\n"
        )
    };
    assert_eq!(
        put(address, Some(&alice.token), &path, b"1234")
            .await
            .status,
        413
    );
    assert_eq!(
        put(address, Some(&alice.token), &path, b"123456")
            .await
            .status,
        413
    );
    // Shorter: the connection ends after 4 of the 5 bytes.
    let mut short = head(5).into_bytes();
    short.extend_from_slice(b"1234");
    assert_eq!(
        files_common::exchange_closed(address, &short).await.status,
        0
    );
    // Longer: the extra bytes are read as a next request, which is unreadable.
    let mut long = head(5).into_bytes();
    long.extend_from_slice(b"12345garbage\r\n\r\n");
    let answered = exchange(address, &long).await;
    assert!(answered.head.contains("204"), "{}", answered.head);
    the_part_holds_its_announced_size(&mut alice, address, upload).await;
    server.shutdown().await;
}

/// The upload holds exactly its 5 bytes, and a second sending is refused;
/// another upload whose part never came is incomplete.
async fn the_part_holds_its_announced_size(
    alice: &mut Session,
    address: std::net::SocketAddr,
    upload: disvoice_protocol::UploadId,
) {
    let general = alice.channel("général");
    let path = format!("/uploads/{upload}");
    let incomplete = alice.begin(general, file("b.txt", 5)).await.unwrap();
    assert_eq!(
        alice.send(general, None, &[incomplete]).await,
        Err(ErrorCode::UploadIncomplete)
    );
    // The first upload holds exactly its 5 bytes; one more part is refused.
    assert_eq!(
        put(address, Some(&alice.token), &path, b"12345")
            .await
            .status,
        409
    );
    let id = alice
        .send(general, None, &[upload])
        .await
        .unwrap()
        .content
        .attachments()[0]
        .id;
    assert_eq!(
        get(address, Some(&alice.token), &format!("/files/{id}"))
            .await
            .body,
        b"12345"
    );
}

/// `docs/PROTOCOL.md`, refusals of the transport: no length, unknown path or
/// method, head beyond 8 KiB, unreadable request; the WebSocket is still
/// served afterwards.
#[tokio::test]
async fn malformed_requests_are_refused() {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config(CHANNELS), data.path()).await;
    let address = server.local_addr();
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let general = alice.channel("général");
    let upload = alice.begin(general, file("a.txt", 3)).await.unwrap();
    let auth = files_common::bearer(Some(&alice.token));
    let chunked = format!(
        "PUT /uploads/{upload} HTTP/1.1\r\nHost: t\r\n{auth}Transfer-Encoding: chunked\r\n\r\n3\r\nabc\r\n0\r\n\r\n"
    );
    assert_eq!(exchange(address, chunked.as_bytes()).await.status, 411);
    let unknown = format!("GET /nothing HTTP/1.1\r\nHost: t\r\n{auth}\r\n");
    assert_eq!(exchange(address, unknown.as_bytes()).await.status, 404);
    let method = format!("DELETE /files/1 HTTP/1.1\r\nHost: t\r\n{auth}\r\n");
    assert_eq!(exchange(address, method.as_bytes()).await.status, 405);
    let long = format!(
        "GET /files/1 HTTP/1.1\r\nHost: t\r\nX-Long: {}\r\n\r\n",
        "a".repeat(9_000)
    );
    assert_eq!(exchange(address, long.as_bytes()).await.status, 431);
    let just_below = format!(
        "GET /files/9 HTTP/1.1\r\nHost: t\r\n{auth}X-Pad: {}\r\n\r\n",
        "a".repeat(7_000)
    );
    assert_eq!(exchange(address, just_below.as_bytes()).await.status, 404);
    assert_eq!(
        exchange(address, b"NOT HTTP AT ALL\r\n\r\n").await.status,
        400
    );
    // A refusal answers an empty body and closes.
    let refused = exchange(address, unknown.as_bytes()).await;
    assert_eq!(refused.header("content-length"), Some("0"));
    assert_eq!(refused.header("connection"), Some("close"));
    assert!(alice.send(general, Some("toujours là"), &[]).await.is_ok());
    server.shutdown().await;
}

/// `docs/PROTOCOL.md`, delays: a body silent for 30 s is cut, nothing is kept,
/// and the part can be sent again.
#[tokio::test]
async fn a_silent_body_is_cut() {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config(CHANNELS), data.path()).await;
    let address = server.local_addr();
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let general = alice.channel("général");
    let upload = alice.begin(general, file("a.txt", 3)).await.unwrap();
    let auth = files_common::bearer(Some(&alice.token));
    let silent =
        format!("PUT /uploads/{upload} HTTP/1.1\r\nHost: t\r\n{auth}Content-Length: 3\r\n\r\na");
    let started = std::time::Instant::now();
    let cut = exchange(address, silent.as_bytes()).await;
    assert_eq!(cut.status, 0, "closed without an answer");
    assert!(started.elapsed() >= std::time::Duration::from_secs(29));
    assert_eq!(stored_files(data.path()), 0);
    let path = format!("/uploads/{upload}");
    assert_eq!(
        put(address, Some(&alice.token), &path, b"abc").await.status,
        204
    );
    server.shutdown().await;
}

/// F232: a file never sent is `404` (a file of a deleted message:
/// `files_messages`).
#[tokio::test]
async fn an_unknown_file_is_not_found() {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config(CHANNELS), data.path()).await;
    let alice = Session::open(server.local_addr(), &Client::new(), "alice").await;
    let missing = FileId::new(42).unwrap();
    let response = get(
        server.local_addr(),
        Some(&alice.token),
        &format!("/files/{missing}"),
    )
    .await;
    assert_eq!(response.status, 404);
    assert!(response.body.is_empty());
    server.shutdown().await;
}
