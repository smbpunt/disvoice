//! T76 PROTOTYPE: malformed and hostile requests, sent by hand over the
//! pinned TLS connection.

use std::time::{Duration, Instant};

use anyhow::Result;

use tokio::io::{AsyncReadExt, AsyncWriteExt};

use super::server::RouterEnv;
use super::transport::FileClient;
use super::{Bench, token_for};

/// What a probe saw.
struct Seen {
    /// Status lines received, in order.
    statuses: Vec<u16>,
    /// Connection closed by the server, and when (from the last byte sent).
    closed_after: Option<Duration>,
}

impl std::fmt::Display for Seen {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let closed = self.closed_after.map_or("still open".to_owned(), |d| {
            format!("closed after {:.0} ms", d.as_secs_f64() * 1000.0)
        });
        write!(f, "statuses {:?}, {closed}", self.statuses)
    }
}

/// Sends `bytes`, optionally keeps the stream open for `hold`, then reads
/// everything until the server closes (or `wait` passes).
async fn exchange(
    files: &FileClient,
    parts: &[&[u8]],
    hold_write_open: bool,
    wait: Duration,
) -> Result<Seen> {
    let mut tls = files.tls().await?;
    for part in parts {
        if tls.write_all(part).await.is_err() {
            break;
        }
    }
    let _ = tls.flush().await;
    if !hold_write_open {
        // close_notify then FIN: the body ends here.
        let _ = tls.shutdown().await;
    }
    let sent = Instant::now();
    let mut received = Vec::new();
    let mut buffer = vec![0; 64 * 1024];
    let closed_after = loop {
        let left = wait.saturating_sub(sent.elapsed());
        match tokio::time::timeout(left, tls.read(&mut buffer)).await {
            Err(_) => break None,
            Ok(Ok(0)) | Ok(Err(_)) => break Some(sent.elapsed()),
            Ok(Ok(read)) => received.extend_from_slice(&buffer[..read]),
        }
    };
    let text = String::from_utf8_lossy(&received);
    let statuses = text
        .match_indices("HTTP/1.")
        .filter_map(|(at, _)| text.get(at + 9..at + 12)?.parse().ok())
        .collect();
    Ok(Seen {
        statuses,
        closed_after,
    })
}

fn put_head(id: u64, token: &str, length: Option<u64>) -> Vec<u8> {
    let length = length.map_or(String::new(), |length| {
        format!("Content-Length: {length}\r\n")
    });
    format!(
        "PUT /uploads/{id} HTTP/1.1\r\nHost: disvoice\r\nAuthorization: Bearer {token}\r\n{length}\r\n"
    )
    .into_bytes()
}

fn get_head(path: &str, token: &str) -> Vec<u8> {
    format!("GET {path} HTTP/1.1\r\nHost: disvoice\r\nAuthorization: Bearer {token}\r\n\r\n")
        .into_bytes()
}

async fn report(bench: &Bench, name: &str, seen: &Seen, extra: &str) {
    // Deletion happens off the request task: give it up to 1 s.
    let started = Instant::now();
    while bench.server.tmp_entries() > 0 && started.elapsed() < Duration::from_secs(1) {
        tokio::time::sleep(Duration::from_millis(1)).await;
    }
    let tmp = match bench.server.tmp_entries() {
        0 => format!(
            "tmp empty ({:.0} ms)",
            started.elapsed().as_secs_f64() * 1000.0
        ),
        left => format!("TMP LEFT {left} after 1 s"),
    };
    println!("probe {name}: {seen}; {tmp}{extra}");
}

/// All probes except the limiter.
pub async fn run(bench: &Bench, env: &RouterEnv) -> Result<()> {
    let name = "prober";
    let connection = bench.connect(name).await?;
    let files = bench.files(&connection, name)?;
    let _drainer = super::drain(connection);
    let token = token_for(name);
    let wait = Duration::from_millis(env.body_timeout_ms.max(env.header_timeout_ms) + 3_000);

    // A 9 KiB head.
    let padding = "a".repeat(9 * 1024);
    let head = format!("GET /files/1 HTTP/1.1\r\nHost: disvoice\r\nX-Pad: {padding}\r\n\r\n");
    let seen = exchange(&files, &[head.as_bytes()], true, wait).await?;
    report(bench, "head_9k", &seen, "").await;

    // A head of exactly 8 000 bytes is still accepted (404: unknown file).
    let base = get_head("/files/999", &token).len() + "X-Pad: \r\n".len();
    let pad = "a".repeat(8000 - base);
    let head = format!(
        "GET /files/999 HTTP/1.1\r\nHost: disvoice\r\nAuthorization: Bearer {token}\r\nX-Pad: {pad}\r\n\r\n"
    );
    let seen = exchange(&files, &[head.as_bytes()], true, wait).await?;
    report(bench, "head_8000", &seen, "").await;

    // PUT without Content-Length.
    let id = bench.new_upload(1000)?;
    let seen = exchange(
        &files,
        &[&put_head(id, &token, None), &[7; 1000]],
        true,
        wait,
    )
    .await?;
    report(bench, "put_without_length", &seen, &stored(bench, id)).await;

    // Transfer-Encoding: chunked.
    let id = bench.new_upload(1000)?;
    let head = format!(
        "PUT /uploads/{id} HTTP/1.1\r\nHost: disvoice\r\nAuthorization: Bearer {token}\r\n\
         Transfer-Encoding: chunked\r\n\r\n3e8\r\n"
    );
    let seen = exchange(
        &files,
        &[head.as_bytes(), &[7; 1000], b"\r\n0\r\n\r\n"],
        true,
        wait,
    )
    .await?;
    report(bench, "put_chunked", &seen, &stored(bench, id)).await;

    // Content-Length different from the announced size.
    for (label, length) in [
        ("length_above_announced", 2000),
        ("length_below_announced", 500),
    ] {
        let id = bench.new_upload(1000)?;
        let body = vec![7; usize::try_from(length)?];
        let seen = exchange(
            &files,
            &[&put_head(id, &token, Some(length)), &body],
            true,
            wait,
        )
        .await?;
        report(bench, label, &seen, &stored(bench, id)).await;
    }

    // Body shorter than Content-Length, then the client ends its side.
    let id = bench.new_upload(1000)?;
    let seen = exchange(
        &files,
        &[&put_head(id, &token, Some(1000)), &[7; 500]],
        false,
        wait,
    )
    .await?;
    report(bench, "body_shorter_then_eof", &seen, &stored(bench, id)).await;

    // Body longer than Content-Length.
    let id = bench.new_upload(1000)?;
    let seen = exchange(
        &files,
        &[&put_head(id, &token, Some(1000)), &[7; 1500]],
        true,
        wait,
    )
    .await?;
    let length = std::fs::metadata(bench.server.stored_file(id))
        .map(|m| m.len())
        .ok();
    report(
        bench,
        "body_longer",
        &seen,
        &format!("; stored length {length:?}"),
    )
    .await;

    // Body silent after 64 KiB of 1 MiB.
    let id = bench.new_upload(1024 * 1024)?;
    let started = Instant::now();
    let seen = exchange(
        &files,
        &[&put_head(id, &token, Some(1024 * 1024)), &[7; 65536]],
        true,
        wait,
    )
    .await?;
    report(
        bench,
        &format!("body_silent (timeout {} ms)", env.body_timeout_ms),
        &seen,
        &format!(
            "{}; total {:.1} s",
            stored(bench, id),
            started.elapsed().as_secs_f64()
        ),
    )
    .await;

    // Nothing at all after TLS.
    let seen = exchange(&files, &[], true, wait).await?;
    report(
        bench,
        &format!("head_silent (timeout {} ms)", env.header_timeout_ms),
        &seen,
        "",
    )
    .await;

    // Garbage, unknown method, unknown path, wrong method.
    let seen = exchange(&files, &[b"\x00\x01garbage\r\n\r\n"], true, wait).await?;
    report(bench, "garbage", &seen, "").await;
    let head =
        format!("DELETE /files/1 HTTP/1.1\r\nHost: d\r\nAuthorization: Bearer {token}\r\n\r\n");
    let seen = exchange(&files, &[head.as_bytes()], true, wait).await?;
    report(bench, "delete", &seen, "").await;
    let seen = exchange(&files, &[&get_head("/nope", &token)], true, wait).await?;
    report(bench, "unknown_path", &seen, "").await;
    let seen = exchange(&files, &[&get_head("/uploads/1", &token)], true, wait).await?;
    report(bench, "get_on_upload", &seen, "").await;
    let seen = exchange(&files, &[b"GET /files/1 HTTP/1.0\r\n\r\n"], true, wait).await?;
    report(bench, "http_1_0_without_token", &seen, "").await;

    // Same upload twice.
    let id = bench.new_upload(10)?;
    let seen = exchange(
        &files,
        &[&put_head(id, &token, Some(10)), &[1; 10]],
        true,
        wait,
    )
    .await?;
    report(bench, "upload_once", &seen, &stored(bench, id)).await;
    let seen = exchange(
        &files,
        &[&put_head(id, &token, Some(10)), &[1; 10]],
        true,
        wait,
    )
    .await?;
    report(bench, "upload_twice", &seen, "").await;

    // Two GET on one connection (keep-alive).
    let mut two = get_head(&format!("/files/{id}"), &token);
    two.extend(get_head(&format!("/files/{id}"), &token));
    let seen = exchange(&files, &[&two], true, wait).await?;
    report(bench, "two_requests_one_connection", &seen, "").await;

    // Fifth simultaneous transfer of one session.
    let mut held = Vec::new();
    for _ in 0..4 {
        let id = bench.new_upload(1024 * 1024)?;
        let mut tls = files.tls().await?;
        tls.write_all(&put_head(id, &token, Some(1024 * 1024)))
            .await?;
        tls.write_all(&[1; 1024]).await?;
        tls.flush().await?;
        held.push(tls);
    }
    tokio::time::sleep(Duration::from_millis(200)).await;
    let id = bench.new_upload(10)?;
    let seen = exchange(
        &files,
        &[&put_head(id, &token, Some(10)), &[1; 10]],
        true,
        wait,
    )
    .await?;
    println!(
        "probe fifth_transfer: {seen}; stored {}",
        bench.server.stored_file(id).exists()
    );
    drop(held);
    tokio::time::sleep(Duration::from_millis(300)).await;
    println!(
        "after dropping the 4 held uploads: tmp entries {}",
        bench.server.tmp_entries()
    );
    Ok(())
}

fn stored(bench: &Bench, id: u64) -> String {
    format!("; stored {}", bench.server.stored_file(id).exists())
}

/// Bad tokens count in the per-IP limit.
pub async fn limiter(bench: &Bench) -> Result<()> {
    let name = "victim";
    let connection = bench.connect(name).await?;
    let files = bench.files(&connection, name)?;
    let _drainer = super::drain(connection);
    let wait = Duration::from_secs(3);
    for attempt in 1..=6 {
        let seen = exchange(&files, &[&get_head("/files/1", "wrong-token")], true, wait).await?;
        println!("limiter bad token {attempt}: {seen}");
    }
    let seen = exchange(
        &files,
        &[&get_head("/files/1", &token_for(name))],
        true,
        wait,
    )
    .await?;
    println!("limiter good token after: {seen}");
    let error = match bench.connect("newcomer").await {
        Ok(_) => "connected".to_owned(),
        Err(error) => format!("{:#}", error),
    };
    println!("limiter websocket after: {error}");
    Ok(())
}
