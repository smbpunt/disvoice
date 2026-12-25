//! Measure (c): a retention pass over the conversations while another
//! session reads a history page every 5 ms.
//!
//! The server has one connection on one thread (`storage/database.rs`):
//! a history read waits behind the job under way. `Model::Queued` reproduces
//! that thread; `Model::TwoConnections` is the literal case of the table
//! (a second connection, which WAL never blocks).

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use rusqlite::{Connection, named_params};

use crate::generate::Rng;
use crate::measure::{Stats, rows};
use crate::queries::{HISTORY, RETENTION_BOUNDS, RETENTION_CANDIDATES, RETENTION_CANDIDATES_BY_ID};
use crate::schema;

/// How the pass shares the database with the reader.
#[derive(Clone, Copy)]
pub(crate) enum Model {
    /// One database thread; one job per batch, `pause` between two.
    Queued { pause: Duration },
    /// One database thread; the whole pass in one job (today's
    /// `apply::run`, which calls `clean` in a single `Database::call`).
    QueuedWholePass,
    /// Reader on its own connection.
    TwoConnections,
}

/// How the candidates are read.
#[derive(Clone, Copy)]
pub(crate) enum Reach {
    /// `RETENTION_CANDIDATES`, the natural query.
    Sorted,
    /// `RETENTION_BOUNDS` once, then `RETENTION_CANDIDATES_BY_ID`.
    ById,
}

/// What one batch reads.
#[derive(Clone, Copy)]
struct Selection {
    before: i64,
    /// Last old direct message, with `Reach::ById`.
    last: Option<i64>,
    size: usize,
}

/// What a pass did and what the reader saw.
pub(crate) struct Pass {
    /// Duration of the bounds query, with `Reach::ById`.
    pub(crate) bounds: Option<Duration>,
    pub(crate) removed: usize,
    pub(crate) batches: Stats,
    pub(crate) reads: Stats,
    pub(crate) total: Duration,
}

/// One transaction: a page of candidates, then each unpinned one deleted
/// alone, like `cleanup::store::batch` and `delete_message`.
/// Returns (messages read, last id read, messages removed).
fn batch(
    connection: &mut Connection,
    selection: Selection,
    after: i64,
) -> Result<(usize, i64, usize)> {
    let tx = connection.transaction()?;
    let Selection { before, last, size } = selection;
    let candidates: Vec<(i64, bool)> = {
        let read = |row: &rusqlite::Row<'_>| Ok((row.get(0)?, row.get(1)?));
        let found: Vec<(i64, bool)> = match last {
            None => tx.prepare_cached(RETENTION_CANDIDATES)?
                .query_map(named_params! {":before": before, ":after": after, ":size": size as i64}, read)?
                .collect::<rusqlite::Result<_>>()?,
            Some(last) => tx.prepare_cached(RETENTION_CANDIDATES_BY_ID)?
                .query_map(
                    named_params! {":before": before, ":after": after, ":last": last, ":size": size as i64},
                    read,
                )?
                .collect::<rusqlite::Result<_>>()?,
        };
        let mut candidates: Vec<(i64, bool)> = Vec::new();
        for candidate in found {
            if candidates.last().is_none_or(|last| last.0 != candidate.0) {
                candidates.push(candidate);
            }
        }
        candidates
    };
    let mut removed = 0;
    {
        let mut delete = tx.prepare_cached("DELETE FROM messages WHERE id = ?1")?;
        for (id, pinned) in &candidates {
            if !pinned {
                delete.execute([id])?;
                removed += 1;
            }
        }
    }
    tx.commit()?;
    let last = candidates.last().map_or(after, |c| c.0);
    Ok((candidates.len(), last, removed))
}

/// Durations of each batch and messages removed.
#[derive(Default)]
struct Batches {
    durations: Vec<Duration>,
    removed: usize,
}

/// Runs batches from `after` until a short page; `between` runs between
/// two batches.
fn all_batches(
    mut run: impl FnMut(i64) -> Result<(usize, i64, usize, Duration)>,
    size: usize,
    mut after: i64,
    mut between: impl FnMut(),
) -> Result<Batches> {
    let mut done = Batches::default();
    loop {
        let (read, last, removed, took) = run(after)?;
        done.durations.push(took);
        done.removed += removed;
        if read < size {
            return Ok(done);
        }
        after = last;
        between();
    }
}

fn timed_batch(
    connection: &mut Connection,
    selection: Selection,
    after: i64,
) -> Result<(usize, i64, usize, Duration)> {
    let start = Instant::now();
    let (read, last, removed) = batch(connection, selection, after)?;
    Ok((read, last, removed, start.elapsed()))
}

type Job = Box<dyn FnOnce(&mut Connection) + Send>;

/// Runs a pass on the database at `path` with `model`; the reader reads
/// the history of one of `places` every 5 ms until the pass ends.
pub(crate) fn pass(
    path: &Path,
    (model, reach): (Model, Reach),
    before: i64,
    size: usize,
    places: &[i64],
) -> Result<Pass> {
    let done = Arc::new(AtomicBool::new(false));
    let (jobs, queue) = mpsc::channel::<Job>();
    let mut owner = schema::open(path)?;
    let db_thread = thread::spawn(move || {
        for job in queue {
            job(&mut owner);
        }
    });
    let reader = {
        let (done, places, jobs, path) =
            (done.clone(), places.to_vec(), jobs.clone(), path.to_owned());
        let own = matches!(model, Model::TwoConnections);
        thread::spawn(move || read_loop(&path, own, &jobs, &places, &done))
    };
    let start = Instant::now();
    let mut own = schema::open(path)?;
    let (bounds, first, last) = match reach {
        Reach::Sorted => (None, 0, None),
        Reach::ById => {
            let bounds_start = Instant::now();
            let (first, last) = match model {
                Model::TwoConnections => bounds_of(&own, before)?,
                _ => submit(&jobs, move |c| bounds_of(c, before))?,
            };
            (Some(bounds_start.elapsed()), first - 1, Some(last))
        }
    };
    let selection = Selection { before, last, size };
    let batches = match model {
        Model::Queued { pause } => all_batches(
            |after| submit(&jobs, move |c| timed_batch(c, selection, after)),
            size,
            first,
            || thread::sleep(pause),
        )?,
        Model::QueuedWholePass => submit(&jobs, move |c| {
            all_batches(|after| timed_batch(c, selection, after), size, first, || {})
        })?,
        Model::TwoConnections => all_batches(
            |after| timed_batch(&mut own, selection, after),
            size,
            first,
            || {},
        )?,
    };
    let total = start.elapsed();
    done.store(true, Ordering::Relaxed);
    let reads = reader
        .join()
        .map_err(|_| anyhow::anyhow!("reader panicked"))??;
    drop(jobs);
    db_thread
        .join()
        .map_err(|_| anyhow::anyhow!("database thread panicked"))?;
    Ok(Pass {
        bounds,
        removed: batches.removed,
        batches: Stats::of(batches.durations),
        reads,
        total,
    })
}

/// First and last old direct message (`RETENTION_BOUNDS`).
fn bounds_of(connection: &Connection, before: i64) -> Result<(i64, i64)> {
    let (first, last): (Option<i64>, Option<i64>) =
        connection.query_row(RETENTION_BOUNDS, named_params! {":before": before}, |row| {
            Ok((row.get(0)?, row.get(1)?))
        })?;
    Ok((first.unwrap_or(1), last.unwrap_or(0)))
}

/// Runs `job` on the database thread and waits for it.
fn submit<R: Send + 'static>(
    jobs: &mpsc::Sender<Job>,
    job: impl FnOnce(&mut Connection) -> Result<R> + Send + 'static,
) -> Result<R> {
    let (reply, response) = mpsc::channel();
    jobs.send(Box::new(move |connection| {
        let _ = reply.send(job(connection));
    }))
    .ok()
    .context("database thread gone")?;
    response.recv().context("no response")?
}

fn read_loop(
    path: &Path,
    own: bool,
    jobs: &mpsc::Sender<Job>,
    places: &[i64],
    done: &AtomicBool,
) -> Result<Stats> {
    let connection = if own { Some(schema::open(path)?) } else { None };
    let mut rng = Rng::new(5);
    let mut samples = Vec::new();
    while !done.load(Ordering::Relaxed) {
        let place = places[rng.below(places.len())];
        let start = Instant::now();
        match &connection {
            Some(connection) => {
                rows(connection, HISTORY, [place])?;
            }
            None => {
                submit(jobs, move |c| rows(c, HISTORY, [place]))?;
            }
        }
        samples.push(start.elapsed());
        thread::sleep(Duration::from_millis(5));
    }
    Ok(Stats::of(samples))
}
