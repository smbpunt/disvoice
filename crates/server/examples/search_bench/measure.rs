//! Bench measurements against the launched server: search pages, sends,
//! sends during 10 searches per second, server memory.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use anyhow::Result;
use disvoice_client_core::Connection;
use disvoice_protocol::{ChannelId, SearchScope};
use disvoice_text::Query;

use crate::clients::{self, Pool};
use crate::corpus::{Generator, Rng};

/// Milliseconds of a duration.
pub(crate) fn ms(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1000.0
}

/// Percentile `p` (0 to 1) of the values.
pub(crate) fn percentile(values: &[f64], p: f64) -> f64 {
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    let rank = ((sorted.len() as f64 - 1.0) * p).round() as usize;
    sorted.get(rank).copied().unwrap_or(f64::NAN)
}

/// Median of the passes and worst pass, "1,23 (1,50)".
pub(crate) fn summary(passes: &[f64], higher_is_worse: bool) -> String {
    let worst = passes.iter().copied().fold(f64::NAN, |a, b| {
        if a.is_nan() || (higher_is_worse && b > a) || (!higher_is_worse && b < a) {
            b
        } else {
            a
        }
    });
    let all: Vec<String> = passes.iter().map(|v| format!("{v:.3}")).collect();
    format!(
        "{:.3} (pire {worst:.3}) [passes : {}]",
        percentile(passes, 0.5),
        all.join(" ; ")
    )
}

/// Search without a usable word: empty round trip.
const IDLE: &str = "aller-retour à vide (recherche sans mot)";

/// Search classes, drawn like T57 (same generator, same
/// indices, same randomness for the three words).
pub(crate) struct QuerySet {
    classes: Vec<(&'static str, Vec<String>)>,
}

impl QuerySet {
    pub(crate) fn new(generator: &Generator, three: Vec<String>) -> Self {
        let usable = |text: &str| !Query::new(text).is_empty();
        let frequent = generator
            .vocab
            .iter()
            .filter(|word| usable(word))
            .take(20)
            .cloned()
            .collect();
        let rare = (0..20)
            .map(|i| generator.vocab[20_000 + i * 487].clone())
            .collect();
        let hidden = vec!["confidentiel".to_owned(); 20];
        Self {
            classes: vec![
                // Fixed cost: same path (session, database thread, empty
                // page), without reading the index.
                (IDLE, vec!["a".to_owned(); 20]),
                ("mot fréquent", frequent),
                ("mot rare", rare),
                ("trois mots", three),
                (
                    "mot des seuls canaux réservés (pire cas des droits)",
                    hidden,
                ),
            ],
        }
    }

    /// Mix of the T57 classes (without the empty round trip), for
    /// the simultaneous trial.
    pub(crate) fn mixed(&self) -> Vec<String> {
        self.classes
            .iter()
            .filter(|(name, _)| *name != IDLE)
            .flat_map(|(_, list)| list.iter().cloned())
            .collect()
    }
}

/// Scope of a search: "whole server", or in turn one of the
/// channels readable by the member.
fn scope(server: bool, readable: &[ChannelId], turn: usize) -> SearchScope {
    if server {
        SearchScope::Server
    } else {
        SearchScope::Channel {
            channel_id: readable[turn % readable.len()],
        }
    }
}

/// p95 (ms) of a page per class and per scope, for one pass: each
/// search of the class `reps` times. Also returns the mean number of
/// results.
pub(crate) async fn query_pass(
    pool: &mut Pool,
    queries: &QuerySet,
    readable: &[ChannelId],
    reps: usize,
) -> Result<Vec<(String, f64, f64)>> {
    let mut out = Vec::new();
    for (name, list) in &queries.classes {
        for server in [false, true] {
            let mut times = Vec::new();
            let mut found = 0;
            for rep in 0..reps {
                for (i, text) in list.iter().enumerate() {
                    let scope = scope(server, readable, i + rep);
                    let (took, count) = clients::search(pool.take().await, scope, text).await?;
                    times.push(ms(took));
                    found += count;
                }
            }
            let label = if server {
                "tout le serveur"
            } else {
                "ce canal"
            };
            let mean = found as f64 / times.len().max(1) as f64;
            out.push((format!("{name} / {label}"), percentile(&times, 0.95), mean));
        }
    }
    Ok(out)
}

/// Medians (ms) of sends with words and without words, alternated, over one
/// pass of `count` sends of each kind.
pub(crate) async fn send_pass(
    pool: &mut Pool,
    channel: ChannelId,
    generator: &Generator,
    count: usize,
) -> Result<(f64, f64)> {
    let mut rng = Rng::new(1234);
    let (mut with_words, mut without) = (Vec::new(), Vec::new());
    for _ in 0..count {
        let body = generator.message(&mut rng);
        let empty = wordless(body.chars().count());
        let took = clients::send(pool.take().await, channel, &body).await?;
        with_words.push(ms(took));
        let took = clients::send(pool.take().await, channel, &empty).await?;
        without.push(ms(took));
    }
    Ok((percentile(&with_words, 0.5), percentile(&without, 0.5)))
}

/// Text without any word (emojis and punctuation) of about `chars`
/// characters: nothing is written into the index for it.
fn wordless(chars: usize) -> String {
    let unit = "🎉 ! ";
    unit.repeat((chars / unit.chars().count()).max(1))
}

/// Maximum resident memory of process `pid` during a phase.
pub(crate) struct RssWatch {
    peak: Arc<AtomicU64>,
    stop: Arc<AtomicBool>,
    thread: std::thread::JoinHandle<()>,
}

impl RssWatch {
    pub(crate) fn start(pid_rss: impl Fn() -> Option<u64> + Send + 'static) -> Self {
        let peak = Arc::new(AtomicU64::new(0));
        let stop = Arc::new(AtomicBool::new(false));
        let (seen, done) = (peak.clone(), stop.clone());
        let thread = std::thread::spawn(move || {
            while !done.load(Ordering::Relaxed) {
                if let Some(kib) = pid_rss() {
                    seen.fetch_max(kib, Ordering::Relaxed);
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        });
        Self { peak, stop, thread }
    }

    /// Stops the monitoring; returns the maximum seen, in MB.
    pub(crate) fn finish(self) -> f64 {
        self.stop.store(true, Ordering::Relaxed);
        let _ = self.thread.join();
        self.peak.load(Ordering::Relaxed) as f64 / 1024.0
    }
}

/// Result of a simultaneous trial: p95 and median of the sends, p95 of the
/// searches, counts.
pub(crate) struct Concurrent {
    pub(crate) send_p95: f64,
    pub(crate) send_median: f64,
    pub(crate) sends: usize,
    pub(crate) search_p95: f64,
    pub(crate) searches: usize,
}

/// Instant from which to count a latency: the scheduled time if we are late
/// (the delay counts), otherwise the wake-up.
async fn origin(due: Instant) -> Instant {
    if due > Instant::now() {
        tokio::time::sleep_until(due.into()).await;
        Instant::now()
    } else {
        due
    }
}

/// A session that sends at `rate` per second during `length`.
async fn sender(
    mut connection: Connection,
    channel: ChannelId,
    bodies: Vec<String>,
    (start, offset, period, length): (Instant, Duration, Duration, Duration),
) -> Result<Vec<f64>> {
    let mut latencies = Vec::new();
    for (k, body) in bodies.iter().enumerate() {
        let due = start + offset + period * u32::try_from(k)?;
        if due >= start + length {
            break;
        }
        let from = origin(due).await;
        clients::send(&mut connection, channel, body).await?;
        latencies.push(ms(from.elapsed()));
    }
    connection.close().await?;
    Ok(latencies)
}

/// A session that searches at `rate` per second during `length`.
async fn searcher(
    mut connection: Connection,
    queries: Vec<(SearchScope, String)>,
    (start, offset, period, length): (Instant, Duration, Duration, Duration),
) -> Result<Vec<f64>> {
    let mut latencies = Vec::new();
    for (k, (scope, text)) in queries.iter().cycle().enumerate() {
        let due = start + offset + period * u32::try_from(k)?;
        if due >= start + length {
            break;
        }
        let from = origin(due).await;
        clients::search(&mut connection, *scope, text).await?;
        latencies.push(ms(from.elapsed()));
    }
    connection.close().await?;
    Ok(latencies)
}

/// 50 sends per second (spread across the sessions of `authors`) and
/// 10 searches per second (across those of `members`) during `length`.
pub(crate) async fn concurrent_pass(
    authors: Pool,
    members: Pool,
    channel: ChannelId,
    (generator, queries, readable): (&Generator, &QuerySet, &[ChannelId]),
    length: Duration,
) -> Result<Concurrent> {
    let authors = authors.into_connections();
    let members = members.into_connections();
    let start = Instant::now() + Duration::from_millis(200);
    let send_period = Duration::from_millis(20) * u32::try_from(authors.len())?;
    let search_period = Duration::from_millis(100) * u32::try_from(members.len())?;
    let mut rng = Rng::new(77);
    let per_author = (length.as_millis() / send_period.as_millis()) as usize + 1;
    let mut senders = Vec::new();
    for (i, connection) in authors.into_iter().enumerate() {
        let bodies = (0..per_author)
            .map(|_| generator.message(&mut rng))
            .collect();
        let offset = Duration::from_millis(20) * u32::try_from(i)?;
        let timing = (start, offset, send_period, length);
        senders.push(tokio::spawn(sender(connection, channel, bodies, timing)));
    }
    let mixed = queries.mixed();
    let mut searchers = Vec::new();
    for (i, connection) in members.into_iter().enumerate() {
        let list = (0..mixed.len())
            .map(|k| {
                (
                    scope(k % 2 == 0, readable, k + i),
                    mixed[(k * 7 + i) % mixed.len()].clone(),
                )
            })
            .collect();
        let offset = Duration::from_millis(100) * u32::try_from(i)?;
        let timing = (start, offset, search_period, length);
        searchers.push(tokio::spawn(searcher(connection, list, timing)));
    }
    let mut sends = Vec::new();
    for task in senders {
        sends.extend(task.await??);
    }
    let mut searches = Vec::new();
    for task in searchers {
        searches.extend(task.await??);
    }
    Ok(Concurrent {
        send_p95: percentile(&sends, 0.95),
        send_median: percentile(&sends, 0.5),
        sends: sends.len(),
        search_p95: percentile(&searches, 0.95),
        searches: searches.len(),
    })
}
