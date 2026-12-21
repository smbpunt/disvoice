//! The single deadline of a load (F408), on the paused Tokio clock, and
//! sizes counted on the bytes received (F409).

mod common;

use std::time::Duration;

use common::fake_net::FakeWorld;
use common::fake_site::Route;
use disvoice_protocol::DEFAULT_MAX_FILE_BYTES;
use disvoice_server::outbound::{Deadline, LOAD_TIME, Outbound, OutboundError, Rules};
use tokio::time::Instant;

const SITE: &str = "93.184.216.34";
/// Limit of a page (1 MB).
const PAGE: usize = 1_000_000;

fn world() -> FakeWorld {
    let world = FakeWorld::new();
    world.resolver.set("site.example", &[SITE]);
    world
}

async fn load(world: &FakeWorld, path: &str, limit: usize) -> Result<Vec<u8>, OutboundError> {
    let link = format!("http://site.example{path}");
    world.load(&link, &Rules::none(), limit).await
}

/// Runs a load and checks that it failed on the deadline, at 10 s.
async fn cut_at_deadline(world: &FakeWorld, path: &str) {
    let start = Instant::now();
    assert_eq!(
        load(world, path, PAGE).await,
        Err(OutboundError::Deadline),
        "{path}"
    );
    let elapsed = start.elapsed();
    assert!(elapsed >= LOAD_TIME, "{path}: {elapsed:?}");
    assert!(
        elapsed < LOAD_TIME + Duration::from_millis(500),
        "{path}: {elapsed:?}"
    );
    // The aborted connection task is dropped at the next turn of the runtime.
    tokio::time::sleep(Duration::from_millis(1)).await;
    assert_eq!(world.net.counts().live, 0, "{path}: connection left open");
}

/// F408: a site that sends one byte per second, in the headers then in the
/// body, is cut at 10 s; so is a site that accepts and never answers.
#[tokio::test(start_paused = true)]
async fn slow_sites_are_cut_at_ten_seconds() {
    let world = world();
    let second = Duration::from_secs(1);
    let head = format!("HTTP/1.1 200 OK\r\nX-Slow: {}", "a".repeat(100));
    world
        .site
        .route("/drip-head", Route::drip(head.as_bytes(), second));
    world.site.route(
        "/drip-body",
        Route::Repeat {
            head: b"HTTP/1.1 200 OK\r\nContent-Length: 100000\r\n\r\n".to_vec(),
            piece: b"<".to_vec(),
            times: usize::MAX,
            every: second,
        },
    );
    world.site.route("/silent", Route::Silent);
    for path in ["/drip-head", "/drip-body", "/silent"] {
        cut_at_deadline(&world, path).await;
    }
}

/// F408: three redirects of 4 seconds each fail: the deadline is shared.
#[tokio::test(start_paused = true)]
async fn three_slow_redirects_share_the_deadline() {
    let world = world();
    let four = Duration::from_secs(4);
    for (from, to) in [("/s1", "/s2"), ("/s2", "/s3"), ("/s3", "/ok")] {
        world
            .site
            .route(from, Route::Delayed(four, Box::new(Route::redirect(to))));
    }
    world.site.route("/ok", Route::page("text/html", "late"));
    cut_at_deadline(&world, "/s1").await;
    assert_eq!(world.site.requests().len(), 3);
}

/// F408: a resolution that never answers fails at the deadline.
#[tokio::test(start_paused = true)]
async fn a_silent_resolution_fails_at_the_deadline() {
    let world = world();
    world.resolver.hang("mute.example");
    let start = Instant::now();
    let result = world
        .outbound
        .fetch("http://mute.example/", &Rules::none(), Deadline::start())
        .await;
    assert_eq!(result.err(), Some(OutboundError::Deadline));
    assert_eq!(start.elapsed(), LOAD_TIME);
    assert_eq!(world.net.connections(), 0);
}

/// F403, F408: the real resolver, called with a passed deadline, gives the
/// hand back at once.
#[tokio::test(start_paused = true)]
async fn the_real_resolver_returns_at_a_passed_deadline() {
    let outbound = Outbound::system();
    let deadline = Deadline::start();
    tokio::time::advance(LOAD_TIME + Duration::from_secs(1)).await;
    let wall = std::time::Instant::now();
    let rules = Rules::none();
    let result = outbound.open("http://localhost/", &rules, deadline).await;
    assert_eq!(result.err(), Some(OutboundError::Deadline));
    assert!(wall.elapsed() < Duration::from_secs(1));
}

/// F409: a `Content-Length: 100` followed by 10 MB gives 100 bytes at most
/// (the rest is never read); a lying large `Content-Length` and an endless
/// body are cut at the limit of received bytes.
#[tokio::test]
async fn sizes_count_received_bytes_not_content_length() {
    let world = world();
    let ten_mb = vec![b'a'; 10_000_000];
    let mut liar = b"HTTP/1.1 200 OK\r\nContent-Length: 100\r\n\r\n".to_vec();
    liar.extend_from_slice(&ten_mb);
    world.site.route("/liar", Route::Raw(liar));
    let mut huge = b"HTTP/1.1 200 OK\r\nContent-Length: 100000000\r\n\r\n".to_vec();
    huge.extend_from_slice(&ten_mb);
    world.site.route("/huge", Route::Raw(huge));
    world.site.route(
        "/endless",
        Route::endless("HTTP/1.1 200 OK\r\n\r\n", vec![b'a'; 65536]),
    );
    assert_eq!(load(&world, "/liar", PAGE).await.unwrap().len(), 100);
    assert_eq!(
        load(&world, "/liar", 50).await,
        Err(OutboundError::TooLarge)
    );
    assert_eq!(
        load(&world, "/huge", PAGE).await,
        Err(OutboundError::TooLarge)
    );
    assert_eq!(
        load(&world, "/endless", PAGE).await,
        Err(OutboundError::TooLarge)
    );
}

/// F409: a page of 1 MB + 1 byte fails, 1 MB passes; an image of
/// `max_file_bytes` + 1 byte fails in chunks, `max_file_bytes` passes.
#[tokio::test]
async fn one_byte_over_the_limit_fails() {
    let world = world();
    world
        .site
        .route("/page", Route::page("text/html", vec![b'p'; PAGE]));
    world
        .site
        .route("/big", Route::page("text/html", vec![b'p'; PAGE + 1]));
    assert_eq!(load(&world, "/page", PAGE).await.unwrap().len(), PAGE);
    assert_eq!(
        load(&world, "/big", PAGE).await,
        Err(OutboundError::TooLarge)
    );
    let max = usize::try_from(DEFAULT_MAX_FILE_BYTES).unwrap();
    world
        .site
        .route("/image", Route::page("image/png", vec![b'i'; max]));
    world
        .site
        .route("/image+1", Route::page("image/png", vec![b'i'; max + 1]));
    assert_eq!(read_chunks(&world, "/image", max).await, Ok(max));
    assert_eq!(
        read_chunks(&world, "/image+1", max).await,
        Err(OutboundError::TooLarge)
    );
}

/// Reads a body in chunks, after a peek, as an image goes to a file;
/// gives its size. No chunk exceeds 512 KiB.
async fn read_chunks(world: &FakeWorld, path: &str, limit: usize) -> Result<usize, OutboundError> {
    let link = format!("http://site.example{path}");
    let mut response = world
        .outbound
        .fetch(&link, &Rules::none(), Deadline::start())
        .await?;
    assert!(response.peek(16).await?.len() <= 16);
    let mut chunks = response.into_chunks(limit);
    let mut total = 0;
    while let Some(chunk) = chunks.next_chunk().await? {
        assert!(chunk.len() <= 512 * 1024, "{}", chunk.len());
        total += chunk.len();
    }
    Ok(total)
}

/// F409: a `gzip` bomb (1 GiB of zeros) stops at 1 MB decompressed, each
/// decoded step staying small; a `gzip` page loads.
#[tokio::test]
async fn a_gzip_bomb_stops_at_the_limit() {
    let world = world();
    world
        .site
        .route("/bomb", Route::GzipZeros { megabytes: 1024 });
    assert_eq!(
        read_chunks(&world, "/bomb", PAGE).await,
        Err(OutboundError::TooLarge)
    );
    world
        .site
        .route("/small", Route::GzipZeros { megabytes: 1 });
    // One MiB of zeros, in a stream without its end: more than 1 MB.
    assert_eq!(
        load(&world, "/small", 2 << 20).await,
        Err(OutboundError::Encoding)
    );
    let page = gzip(b"<title>compressed</title>");
    world.site.route(
        "/page",
        Route::Page {
            status: 200,
            headers: vec![("Content-Encoding".into(), "gzip".into())],
            body: page,
        },
    );
    assert_eq!(
        load(&world, "/page", PAGE).await.unwrap(),
        b"<title>compressed</title>"
    );
}

fn gzip(data: &[u8]) -> Vec<u8> {
    use std::io::Write;
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    encoder.write_all(data).unwrap();
    encoder.finish().unwrap()
}

/// F409: an encoding that was not asked for fails, `gzip` twice too.
#[tokio::test]
async fn an_encoding_not_asked_for_fails() {
    let world = world();
    for (i, value) in [
        "br",
        "deflate",
        "gzip, gzip",
        "zstd",
        "compress",
        "identity",
    ]
    .iter()
    .enumerate()
    {
        let path = format!("/e{i}");
        world.site.route(
            &path,
            Route::Page {
                status: 200,
                headers: vec![("Content-Encoding".into(), (*value).into())],
                body: b"abcd".to_vec(),
            },
        );
        assert_eq!(
            load(&world, &path, PAGE).await,
            Err(OutboundError::Encoding),
            "{value}"
        );
    }
    let twice = b"HTTP/1.1 200 OK\r\nContent-Encoding: gzip\r\nContent-Encoding: gzip\r\n\
                  Content-Length: 4\r\n\r\nabcd";
    world.site.route("/twice", Route::Raw(twice.to_vec()));
    assert_eq!(
        load(&world, "/twice", PAGE).await,
        Err(OutboundError::Encoding)
    );
}

/// F409: headers of 1 MB fail (bounded at 16 KiB); so do a chunk extension
/// and trailers of 1 MB in a chunked body.
#[tokio::test]
async fn oversized_heads_extensions_and_trailers_fail() {
    let world = world();
    let mut head = b"HTTP/1.1 200 OK\r\n".to_vec();
    for _ in 0..1000 {
        head.extend_from_slice(format!("X-Big: {}\r\n", "a".repeat(1000)).as_bytes());
    }
    head.extend_from_slice(b"Content-Length: 0\r\n\r\n");
    world.site.route("/head", Route::Raw(head));
    let mut one_line = b"HTTP/1.1 200 OK\r\nX-Big: ".to_vec();
    one_line.extend_from_slice(&vec![b'a'; 1 << 20]);
    one_line.extend_from_slice(b"\r\nContent-Length: 0\r\n\r\n");
    world.site.route("/line", Route::Raw(one_line));
    let mut extension = b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n5;a=".to_vec();
    extension.extend_from_slice(&vec![b'a'; 1 << 20]);
    extension.extend_from_slice(b"\r\nhello\r\n0\r\n\r\n");
    world.site.route("/extension", Route::Raw(extension));
    let mut trailers =
        b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nhello\r\n0\r\n".to_vec();
    for _ in 0..1000 {
        trailers.extend_from_slice(format!("X-T: {}\r\n", "a".repeat(1000)).as_bytes());
    }
    trailers.extend_from_slice(b"\r\n");
    world.site.route("/trailers", Route::Raw(trailers));
    for path in ["/head", "/line", "/extension", "/trailers"] {
        assert_eq!(
            load(&world, path, PAGE).await,
            Err(OutboundError::Protocol),
            "{path}"
        );
    }
}

/// F409, F408: endless `1xx` responses never fill memory and end at the
/// deadline.
#[tokio::test(start_paused = true)]
async fn endless_informational_responses_end_at_the_deadline() {
    let world = world();
    world.site.route(
        "/continue",
        Route::Repeat {
            head: Vec::new(),
            piece: b"HTTP/1.1 100 Continue\r\n\r\n".to_vec(),
            times: usize::MAX,
            every: Duration::from_millis(10),
        },
    );
    cut_at_deadline(&world, "/continue").await;
    assert_eq!(world.net.connections(), 1);
}
