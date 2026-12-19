//! Timings and query plans.

use std::collections::HashMap;
use std::fmt;
use std::time::{Duration, Instant};

use anyhow::Result;
use rusqlite::{Connection, Params};

use crate::queries::{LIST_PAGE, PARTICIPANTS};

/// Distribution of a series of durations.
pub(crate) struct Stats {
    pub(crate) runs: usize,
    pub(crate) p50: Duration,
    pub(crate) p95: Duration,
    pub(crate) max: Duration,
}

impl Stats {
    pub(crate) fn of(mut samples: Vec<Duration>) -> Self {
        samples.sort();
        let at = |q: f64| {
            let index = ((samples.len() as f64 - 1.0) * q).round() as usize;
            samples.get(index).copied().unwrap_or_default()
        };
        Self {
            runs: samples.len(),
            p50: at(0.5),
            p95: at(0.95),
            max: samples.last().copied().unwrap_or_default(),
        }
    }
}

impl fmt::Display for Stats {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "p50 {:.2} ms, p95 {:.2} ms, max {:.2} ms ({} runs)",
            ms(self.p50),
            ms(self.p95),
            ms(self.max),
            self.runs
        )
    }
}

pub(crate) fn ms(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1000.0
}

/// Runs `f` five times to warm the cache, then `runs` times.
pub(crate) fn repeat(runs: usize, mut f: impl FnMut() -> Result<usize>) -> Result<(Stats, usize)> {
    let mut rows = 0;
    for _ in 0..5 {
        rows = f()?;
    }
    let mut samples = Vec::with_capacity(runs);
    for _ in 0..runs {
        let start = Instant::now();
        rows = f()?;
        samples.push(start.elapsed());
    }
    Ok((Stats::of(samples), rows))
}

/// Runs `sql` and reads every row; returns the number of rows.
pub(crate) fn rows(connection: &Connection, sql: &str, params: impl Params) -> Result<usize> {
    let mut statement = connection.prepare_cached(sql)?;
    let mut rows = statement.query(params)?;
    let mut count = 0;
    while let Some(row) = rows.next()? {
        let _: rusqlite::types::Value = row.get(0)?;
        count += 1;
    }
    Ok(count)
}

/// The first page of the list with the participants of each line.
pub(crate) fn list_page(connection: &Connection, user: i64) -> Result<usize> {
    let mut page = connection.prepare_cached(LIST_PAGE)?;
    let ids: Vec<i64> = page
        .query_map([user], |row| row.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    for id in &ids {
        rows(connection, PARTICIPANTS, [id])?;
    }
    Ok(ids.len())
}

/// `EXPLAIN QUERY PLAN` of `sql`, indented like the sqlite3 shell.
pub(crate) fn explain(connection: &Connection, sql: &str) -> Result<String> {
    let mut statement = connection.prepare(&format!("EXPLAIN QUERY PLAN {sql}"))?;
    let nulls = vec![rusqlite::types::Null; statement.parameter_count()];
    let lines = statement.query_map(rusqlite::params_from_iter(nulls), |row| {
        Ok((
            row.get::<_, i64>(0)?,
            row.get::<_, i64>(1)?,
            row.get::<_, String>(3)?,
        ))
    })?;
    let mut depth: HashMap<i64, usize> = HashMap::new();
    let mut out = String::new();
    for line in lines {
        let (id, parent, detail) = line?;
        let level = depth.get(&parent).map_or(0, |d| d + 1);
        depth.insert(id, level);
        out.push_str(&format!("{}{}\n", "  ".repeat(level), detail));
    }
    Ok(out)
}
