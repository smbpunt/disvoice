//! T76 PROTOTYPE (throwaway): HTTP file transfers on the WebSocket port.
//!
//! Starts the real server (with the temporary router patch) in a child
//! process and measures the criteria of row T76 of `docs/PLAN.md`.
//!
//! ```text
//! cargo run --release -p disvoice-client-core --example file_bench -- \
//!     <scenario> <server track a|b> <client hyper|manual> <writer tokio|blocking> <run label>
//! ```
//! Scenarios: `mixed`, `transfer`, `concurrent`, `cancel`, `session_close`,
//! `probes`, `probes_long` (default 10 s / 30 s timeouts), `limiter`.

mod probes;
mod server;
mod transport;

use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use disvoice_client_core::{
    ConnectRequest, Connection, Identity, KnownServers, ServerAddress, connect,
};
use disvoice_protocol::{ChannelId, ChannelKind, ClientMessage, Nickname, ServerMessage};
use sha2::{Digest, Sha256};
use tokio::sync::watch;

use server::{RouterEnv, Server, rss_kib};
use transport::{ClientTrack, FileClient, Outcome};

const MIB: u64 = 1024 * 1024;
const BIG: u64 = 100 * MIB;

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("--serve") {
        return server::serve(Path::new(&args[1]), Path::new(&args[2]));
    }
    let [scenario, track, client, writer, label] = args.as_slice() else {
        bail!("usage: <scenario> <a|b> <hyper|manual> <tokio|blocking> <label>");
    };
    let long = scenario == "probes_long";
    let env = RouterEnv {
        track: if track == "b" { "b" } else { "a" },
        writer: if writer == "blocking" {
            "blocking"
        } else {
            "tokio"
        },
        header_timeout_ms: if long { 10_000 } else { 2_000 },
        body_timeout_ms: if long { 30_000 } else { 2_000 },
    };
    let client = if client == "manual" {
        ClientTrack::Manual
    } else {
        ClientTrack::Hyper
    };
    let root = std::env::temp_dir()
        .join("t76")
        .join(format!("{scenario}-{track}-{label}"));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root)?;
    let runtime = tokio::runtime::Runtime::new()?;
    let server = Server::spawn(&root, &env)?;
    println!(
        "== {scenario} server={} client={client:?} writer={} run={label}",
        env.track, env.writer
    );
    let bench = Arc::new(Bench {
        root: root.clone(),
        server,
        client,
        next_id: AtomicU64::new(1),
    });
    let result = runtime.block_on(async {
        match scenario.as_str() {
            "mixed" => mixed(&bench).await,
            "transfer" => transfer(&bench).await,
            "concurrent" => concurrent(&bench).await,
            "cancel" => cancel(&bench).await,
            "session_close" => session_close(&bench).await,
            "probes" | "probes_long" => probes::run(&bench, &env).await,
            "limiter" => probes::limiter(&bench).await,
            other => bail!("unknown scenario {other}"),
        }
    });
    drop(runtime);
    let Ok(bench) = Arc::try_unwrap(bench) else {
        bail!("bench still shared");
    };
    bench.server.stop()?;
    result
}

/// Shared bench state.
pub struct Bench {
    pub root: PathBuf,
    pub server: Server,
    pub client: ClientTrack,
    next_id: AtomicU64,
}

/// Session token of the prototype (same rule as the router).
pub fn token_for(nickname: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(b"disvoice-t76");
    hasher.update(nickname.as_bytes());
    hex::encode(hasher.finalize())
}

impl Bench {
    pub fn new_upload(&self, size: u64) -> Result<u64> {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        self.server.announce(id, size)?;
        Ok(id)
    }

    /// Connects a real client-core session.
    pub async fn connect(&self, name: &str) -> Result<Connection> {
        let dir = self.root.join("ids").join(name);
        std::fs::create_dir_all(&dir)?;
        let identity = Identity::load_or_create(&dir)?.0;
        let address = self.server.address;
        let request = ConnectRequest {
            address: ServerAddress::new(&address.ip().to_string(), address.port())?,
            nickname: Nickname::new(name)?,
            password: None,
        };
        let known = self.root.join("known").join(name);
        std::fs::create_dir_all(&known)?;
        let mut known = KnownServers::load(&known)?;
        connect(&request, &identity, &mut known)
            .await
            .with_context(|| format!("connection of {name}"))
    }

    /// File client for the session `name`.
    pub fn files(&self, connection: &Connection, name: &str) -> Result<FileClient> {
        FileClient::new(
            self.server.address,
            &connection.certificate_fingerprint().to_string(),
            &token_for(name),
            self.client,
        )
    }

    /// Random file of `size` bytes (xorshift), with its SHA-256.
    pub fn random_file(&self, name: &str, size: u64) -> Result<(PathBuf, String)> {
        use std::io::Write;
        let path = self.root.join(name);
        let mut file = std::io::BufWriter::new(std::fs::File::create(&path)?);
        let mut hasher = Sha256::new();
        let mut state: u64 = 0x9E37_79B9_7F4A_7C15 ^ size;
        let mut block = vec![0u8; MIB as usize];
        let mut left = size;
        while left > 0 {
            for chunk in block.chunks_mut(8) {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                let bytes = state.to_le_bytes();
                chunk.copy_from_slice(&bytes[..chunk.len()]);
            }
            let take = usize::try_from(left.min(MIB))?;
            hasher.update(&block[..take]);
            file.write_all(&block[..take])?;
            left -= take as u64;
        }
        file.flush()?;
        Ok((path, hex::encode(hasher.finalize())))
    }
}

/// Reads and drops what the server pushes to a session, so its outbox never
/// fills.
fn drain(mut connection: Connection) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move { while connection.next_message().await.is_ok() {} })
}

fn sha_of(path: &Path) -> Result<String> {
    let bytes = std::fs::read(path)?;
    Ok(hex::encode(Sha256::digest(&bytes)))
}

fn never_cancel() -> watch::Receiver<bool> {
    let (sender, receiver) = watch::channel(false);
    std::mem::forget(sender);
    receiver
}

/// 1 000 WebSocket connections and 1 000 HTTP requests, interleaved, by 20
/// workers.
async fn mixed(bench: &Arc<Bench>) -> Result<()> {
    const WORKERS: usize = 20;
    const ROUNDS: usize = 50;
    // The per-IP limiter counts an authentication in progress as a failure
    // until it succeeds: at most 5 at once from one address. Anchors are
    // connected one by one, churn connections 4 at a time.
    let mut anchors = Vec::new();
    for worker in 0..WORKERS {
        let name = format!("anchor{worker}");
        let connection = bench.connect(&name).await?;
        let files = bench.files(&connection, &name)?;
        anchors.push((files, drain(connection)));
    }
    let gate = Arc::new(tokio::sync::Semaphore::new(4));
    let started = Instant::now();
    let mut tasks = Vec::new();
    for (worker, (files, _)) in anchors.iter().enumerate() {
        let (bench, files, gate) = (Arc::clone(bench), files.clone(), Arc::clone(&gate));
        tasks.push(tokio::spawn(async move {
            mixed_worker(&bench, files, gate, worker, ROUNDS).await
        }));
    }
    let (mut ws_ok, mut ws_failed, mut http_ok, mut http_failed) = (0, 0, 0, 0);
    let mut errors = Vec::new();
    for task in tasks {
        let tally = task.await?;
        ws_ok += tally.ws_ok;
        ws_failed += tally.ws_failed;
        http_ok += tally.http_ok;
        http_failed += tally.http_failed;
        errors.extend(tally.errors);
    }
    println!(
        "mixed: websocket {ws_ok} ok / {ws_failed} failed, http {http_ok} ok / {http_failed} \
         failed, {:.1} s",
        started.elapsed().as_secs_f64()
    );
    for error in errors.iter().take(10) {
        println!("  error: {error}");
    }
    Ok(())
}

#[derive(Default)]
struct Tally {
    ws_ok: usize,
    ws_failed: usize,
    http_ok: usize,
    http_failed: usize,
    errors: Vec<String>,
}

async fn mixed_worker(
    bench: &Bench,
    files: FileClient,
    gate: Arc<tokio::sync::Semaphore>,
    worker: usize,
    rounds: usize,
) -> Tally {
    let mut tally = Tally::default();
    let source = bench.root.join(format!("small-{worker}"));
    let _ = std::fs::write(&source, vec![worker as u8; 16 * 1024]);
    let mut last_upload = None;
    for round in 0..rounds {
        let permit = gate.acquire().await;
        let connected = bench.connect(&format!("churn{worker}")).await;
        drop(permit);
        match connected {
            Ok(connection) => {
                let _ = connection.close().await;
                tally.ws_ok += 1;
            }
            Err(error) => {
                tally.ws_failed += 1;
                tally.errors.push(format!("ws: {error:#}"));
            }
        }
        let outcome = if round % 2 == 0 {
            mixed_put(bench, &files, &source).await.map(|id| {
                last_upload = Some(id);
            })
        } else {
            mixed_get(bench, &files, last_upload, worker).await
        };
        match outcome {
            Ok(()) => tally.http_ok += 1,
            Err(error) => {
                tally.http_failed += 1;
                tally.errors.push(format!("http: {error:#}"));
            }
        }
    }
    tally
}

async fn mixed_put(bench: &Bench, files: &FileClient, source: &Path) -> Result<u64> {
    let id = bench.new_upload(16 * 1024)?;
    let progress = Arc::new(AtomicU64::new(0));
    match files.upload(id, source, progress, never_cancel()).await? {
        Outcome::Status(204) => Ok(id),
        other => bail!("upload {id}: {other:?}"),
    }
}

async fn mixed_get(
    bench: &Bench,
    files: &FileClient,
    id: Option<u64>,
    worker: usize,
) -> Result<()> {
    let id = id.context("nothing uploaded")?;
    let destination = bench.root.join(format!("got-{worker}"));
    let progress = AtomicU64::new(0);
    let (status, length, _) = files.download(id, &destination, &progress).await?;
    if status != 200 || length != 16 * 1024 {
        bail!("download {id}: status {status}, {length} bytes");
    }
    Ok(())
}

/// Upload then download of 100 MiB: content and throughput.
async fn transfer(bench: &Bench) -> Result<()> {
    let (source, source_sha) = bench.random_file("big", BIG)?;
    let name = "mover";
    let connection = bench.connect(name).await?;
    let files = bench.files(&connection, name)?;
    let _drainer = drain(connection);
    let id = bench.new_upload(BIG)?;
    let progress = Arc::new(AtomicU64::new(0));
    let started = Instant::now();
    let outcome = files
        .upload(id, &source, Arc::clone(&progress), never_cancel())
        .await?;
    let up = started.elapsed();
    let stored_sha = sha_of(&bench.server.stored_file(id))?;
    let destination = bench.root.join("downloaded");
    let started = Instant::now();
    let (status, length, received_sha) = files.download(id, &destination, &progress).await?;
    let down = started.elapsed();
    let mb = BIG as f64 / 1e6;
    println!(
        "transfer: upload {outcome:?} {:.3} s = {:.0} MB/s; download {status} {length} bytes \
         {:.3} s = {:.0} MB/s; sha source=stored {} source=downloaded {}",
        up.as_secs_f64(),
        mb / up.as_secs_f64(),
        down.as_secs_f64(),
        mb / down.as_secs_f64(),
        source_sha == stored_sha,
        source_sha == received_sha,
    );
    Ok(())
}

fn first_text_channel(connection: &Connection) -> Result<ChannelId> {
    connection
        .welcome()
        .server
        .channels
        .iter()
        .find(|channel| channel.kind == ChannelKind::Text)
        .map(|channel| channel.id)
        .context("no text channel")
}

/// Sends `fetch_pins` every 110 ms and records each request → `ack` time.
async fn pinger(
    mut connection: Connection,
    stop: watch::Receiver<bool>,
) -> Result<Vec<(Instant, Duration)>> {
    let channel_id = first_text_channel(&connection)?;
    let mut samples = Vec::new();
    while !*stop.borrow() {
        let sent = Instant::now();
        let request = ClientMessage::FetchPins {
            channel_id,
            before: None,
        };
        let id = connection.send(request).await?;
        loop {
            match connection.next_message().await? {
                ServerMessage::Ack { request_id } if request_id == id => break,
                ServerMessage::Error {
                    request_id: Some(request_id),
                    ..
                } if request_id == id => break,
                _ => {}
            }
        }
        samples.push((sent, sent.elapsed()));
        tokio::time::sleep(Duration::from_millis(110)).await;
    }
    Ok(samples)
}

fn percentile(values: &mut [f64], p: f64) -> f64 {
    if values.is_empty() {
        return f64::NAN;
    }
    values.sort_by(f64::total_cmp);
    let rank = ((p / 100.0) * values.len() as f64).ceil() as usize;
    values[rank.clamp(1, values.len()) - 1]
}

/// 5 simultaneous uploads of 100 MiB: server memory and WebSocket round trip.
async fn concurrent(bench: &Bench) -> Result<()> {
    const UPLOADERS: usize = 5;
    const PINGERS: usize = 10;
    const WAVES: usize = 10;
    let (source, source_sha) = bench.random_file("big", BIG)?;
    let mut clients = Vec::new();
    let mut drainers = Vec::new();
    for index in 0..UPLOADERS {
        let name = format!("up{index}");
        let connection = bench.connect(&name).await?;
        clients.push(bench.files(&connection, &name)?);
        drainers.push(drain(connection));
    }
    // Warm-up: one small transfer per track.
    let warm = bench.root.join("warm");
    std::fs::write(&warm, vec![1u8; 1024 * 1024])?;
    let id = bench.new_upload(1024 * 1024)?;
    clients[0]
        .upload(id, &warm, Arc::new(AtomicU64::new(0)), never_cancel())
        .await?;
    let (stop_sender, stop) = watch::channel(false);
    let mut pingers = Vec::new();
    for index in 0..PINGERS {
        let connection = bench.connect(&format!("ping{index}")).await?;
        pingers.push(tokio::spawn(pinger(connection, stop.clone())));
    }
    let pid = bench.server.pid();
    // Baseline: 1 s of samples, sessions connected and idle but pinging.
    let mut baseline = Vec::new();
    let until = Instant::now() + Duration::from_secs(1);
    while Instant::now() < until {
        baseline.extend(rss_kib(pid));
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let base = percentile(
        &mut baseline.iter().map(|v| *v as f64).collect::<Vec<_>>(),
        50.0,
    );
    let (sampling_sender, sampling) = watch::channel(false);
    let sampler = tokio::spawn(async move {
        let mut peak = 0;
        let mut samples = 0;
        while !*sampling.borrow() {
            if let Some(rss) = rss_kib(pid) {
                peak = peak.max(rss);
                samples += 1;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        (peak, samples)
    });
    // Waves of 5 simultaneous uploads, so that the round trip has samples.
    let mut windows = Vec::new();
    let (mut intact, mut total) = (0, 0);
    for _ in 0..WAVES {
        let wave_start = Instant::now();
        let mut uploads = Vec::new();
        for client in &clients {
            let id = bench.new_upload(BIG)?;
            let (client, source) = (client.clone(), source.clone());
            uploads.push((
                id,
                tokio::spawn(async move {
                    let progress = Arc::new(AtomicU64::new(0));
                    client.upload(id, &source, progress, never_cancel()).await
                }),
            ));
        }
        let mut results = Vec::new();
        for (id, upload) in uploads {
            results.push((id, upload.await??));
        }
        windows.push((wave_start, wave_start.elapsed()));
        for (id, outcome) in results {
            total += 1;
            let stored = bench.server.stored_file(id);
            if outcome == Outcome::Status(204) && sha_of(&stored)? == source_sha {
                intact += 1;
            }
            // Free the disk between waves.
            let _ = std::fs::remove_file(stored);
        }
    }
    sampling_sender.send(true)?;
    let (peak, samples) = sampler.await?;
    let after = rss_kib(pid).unwrap_or(0);
    stop_sender.send(true)?;
    let first = windows.first().map(|w| w.0).context("no wave")?;
    let mut during = Vec::new();
    let mut before = Vec::new();
    for pinger in pingers {
        for (sent, rtt) in pinger.await?? {
            let ms = rtt.as_secs_f64() * 1000.0;
            if windows
                .iter()
                .any(|(start, length)| sent >= *start && sent <= *start + *length)
            {
                during.push(ms);
            } else if sent < first {
                before.push(ms);
            }
        }
    }
    let mut seconds: Vec<f64> = windows.iter().map(|w| w.1.as_secs_f64()).collect();
    println!(
        "concurrent: {intact}/{total} stored intact, {WAVES} waves of {UPLOADERS}, wave median {:.2} s (max {:.2} s), aggregate {:.0} MB/s at the median",
        percentile(&mut seconds.clone(), 50.0),
        percentile(&mut seconds.clone(), 100.0),
        (UPLOADERS as f64 * BIG as f64 / 1e6) / percentile(&mut seconds, 50.0)
    );
    println!(
        "  rss baseline {:.1} MiB, peak {:.1} MiB (+{:.1} MiB, {samples} samples), after {:.1} MiB",
        base / 1024.0,
        peak as f64 / 1024.0,
        (peak as f64 - base) / 1024.0,
        after as f64 / 1024.0
    );
    let samples_during = during.len();
    println!(
        "  ws round trip during uploads: n={samples_during} p50={:.2} ms p95={:.2} ms max={:.2} ms; \
         before: n={} p95={:.2} ms",
        percentile(&mut during.clone(), 50.0),
        percentile(&mut during.clone(), 95.0),
        percentile(&mut during, 100.0),
        before.len(),
        percentile(&mut before, 95.0),
    );
    drop(drainers);
    Ok(())
}

/// Cancellation at half: time until the temporary file is gone.
async fn cancel(bench: &Bench) -> Result<()> {
    let (source, _) = bench.random_file("big", BIG)?;
    let name = "canceller";
    let connection = bench.connect(name).await?;
    let files = bench.files(&connection, name)?;
    let _drainer = drain(connection);
    let id = bench.new_upload(BIG)?;
    let progress = Arc::new(AtomicU64::new(0));
    let (cancel, cancelled) = watch::channel(false);
    let upload = {
        let (files, source, progress) = (files.clone(), source.clone(), Arc::clone(&progress));
        tokio::spawn(async move { files.upload(id, &source, progress, cancelled).await })
    };
    while progress.load(Ordering::Relaxed) < BIG / 2 {
        tokio::time::sleep(Duration::from_micros(200)).await;
    }
    let existed = bench.server.tmp_file(id).exists();
    let at = Instant::now();
    cancel.send(true)?;
    let tmp = bench.server.tmp_file(id);
    let gone = wait_gone(&tmp, Duration::from_secs(5));
    let (outcome, gone) = tokio::join!(upload, gone);
    let outcome = outcome??;
    let _ = at;
    println!(
        "cancel: outcome {outcome:?}, tmp existed at cancel {existed}, gone after {}, \
         stored file present {}, tmp entries {}",
        gone.map_or("NOT GONE (5 s)".to_owned(), |d| format!(
            "{:.1} ms",
            d.as_secs_f64() * 1000.0
        )),
        bench.server.stored_file(id).exists(),
        bench.server.tmp_entries(),
    );
    Ok(())
}

/// Waits until `path` no longer exists; returns how long it took.
pub async fn wait_gone(path: &Path, limit: Duration) -> Option<Duration> {
    let started = Instant::now();
    while started.elapsed() < limit {
        if !path.exists() {
            return Some(started.elapsed());
        }
        tokio::time::sleep(Duration::from_millis(1)).await;
    }
    None
}

/// The WebSocket session closes in the middle of an upload.
async fn session_close(bench: &Bench) -> Result<()> {
    let (source, _) = bench.random_file("big", BIG)?;
    let name = "closer";
    let connection = bench.connect(name).await?;
    let files = bench.files(&connection, name)?;
    let id = bench.new_upload(BIG)?;
    let progress = Arc::new(AtomicU64::new(0));
    let upload = {
        let (files, source, progress) = (files.clone(), source.clone(), Arc::clone(&progress));
        tokio::spawn(async move {
            files
                .upload(id, &source, Arc::clone(&progress), never_cancel())
                .await
        })
    };
    while progress.load(Ordering::Relaxed) < BIG / 2 {
        tokio::time::sleep(Duration::from_micros(200)).await;
    }
    let closed_at = Instant::now();
    connection.close().await?;
    let tmp = bench.server.tmp_file(id);
    let gone = wait_gone(&tmp, Duration::from_secs(5));
    let (outcome, gone) = tokio::join!(upload, gone);
    let outcome = outcome?;
    let ended = closed_at.elapsed();
    let destination = bench.root.join("after-close");
    let after = files
        .download(1, &destination, &AtomicU64::new(0))
        .await
        .map(|(status, ..)| status);
    println!(
        "session_close: upload ended {:.1} ms after close with {:?}; tmp gone after {}; \
         stored {}; request with the old token: {:?}",
        ended.as_secs_f64() * 1000.0,
        outcome.map_err(|error| error.to_string()),
        gone.map_or("NOT GONE".to_owned(), |d| format!(
            "{:.1} ms",
            d.as_secs_f64() * 1000.0
        )),
        bench.server.stored_file(id).exists(),
        after.map_err(|error| error.to_string()),
    );
    Ok(())
}

/// Address of the bench server.
pub fn address(bench: &Bench) -> SocketAddr {
    bench.server.address
}
