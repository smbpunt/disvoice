//! Mesures du banc contre le serveur lancé : pages de recherche, envois,
//! envois pendant 10 recherches par seconde, mémoire du serveur.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use anyhow::Result;
use disvoice_client_core::Connection;
use disvoice_protocol::{ChannelId, SearchScope};
use disvoice_text::Query;

use crate::clients::{self, Pool};
use crate::corpus::{Generator, Rng};

/// Millisecondes d'une durée.
pub(crate) fn ms(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1000.0
}

/// Centile `p` (0 à 1) des valeurs.
pub(crate) fn percentile(values: &[f64], p: f64) -> f64 {
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    let rank = ((sorted.len() as f64 - 1.0) * p).round() as usize;
    sorted.get(rank).copied().unwrap_or(f64::NAN)
}

/// Médiane des passes et pire passe, « 1,23 (1,50) ».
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

/// Recherche sans mot utilisable : aller-retour à vide.
const IDLE: &str = "aller-retour à vide (recherche sans mot)";

/// Classes de recherches, tirées comme T57 (même générateur, mêmes
/// indices, même hasard pour les trois mots).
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
                // Coût fixe : même trajet (session, fil de la base, page
                // vide), sans lecture de l'index.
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

    /// Mélange des classes de T57 (sans l'aller-retour à vide), pour
    /// l'essai simultané.
    pub(crate) fn mixed(&self) -> Vec<String> {
        self.classes
            .iter()
            .filter(|(name, _)| *name != IDLE)
            .flat_map(|(_, list)| list.iter().cloned())
            .collect()
    }
}

/// Portée d'une recherche : « tout le serveur », ou à tour de rôle un des
/// canaux lisibles par le membre.
fn scope(server: bool, readable: &[ChannelId], turn: usize) -> SearchScope {
    if server {
        SearchScope::Server
    } else {
        SearchScope::Channel {
            channel_id: readable[turn % readable.len()],
        }
    }
}

/// p95 (ms) d'une page par classe et par portée, pour une passe : chaque
/// recherche de la classe `reps` fois. Rend aussi le nombre moyen de
/// résultats.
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

/// Médianes (ms) des envois avec mots et sans mot, alternés, sur une
/// passe de `count` envois de chaque sorte.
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

/// Texte sans aucun mot (emojis et ponctuation) d'environ `chars`
/// caractères : rien n'est écrit dans l'index pour lui.
fn wordless(chars: usize) -> String {
    let unit = "🎉 ! ";
    unit.repeat((chars / unit.chars().count()).max(1))
}

/// Mémoire résidente maximale du processus `pid` pendant une phase.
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

    /// Arrête la surveillance ; rend le maximum vu, en Mo.
    pub(crate) fn finish(self) -> f64 {
        self.stop.store(true, Ordering::Relaxed);
        let _ = self.thread.join();
        self.peak.load(Ordering::Relaxed) as f64 / 1024.0
    }
}

/// Résultat d'un essai simultané : p95 et médiane des envois, p95 des
/// recherches, nombres.
pub(crate) struct Concurrent {
    pub(crate) send_p95: f64,
    pub(crate) send_median: f64,
    pub(crate) sends: usize,
    pub(crate) search_p95: f64,
    pub(crate) searches: usize,
}

/// Instant d'où compter une latence : l'heure prévue si on est en retard
/// (le retard compte), sinon le réveil.
async fn origin(due: Instant) -> Instant {
    if due > Instant::now() {
        tokio::time::sleep_until(due.into()).await;
        Instant::now()
    } else {
        due
    }
}

/// Une session qui envoie à `rate` par seconde pendant `length`.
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

/// Une session qui cherche à `rate` par seconde pendant `length`.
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

/// 50 envois par seconde (répartis entre les sessions de `authors`) et
/// 10 recherches par seconde (entre celles de `members`) pendant `length`.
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
