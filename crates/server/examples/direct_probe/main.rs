//! T117 prototype (V1.8): cost of direct messages in SQLite.
//!
//! Builds the database of the table (real schema 0001 to 0016 plus the
//! schema planned for 0017; 2,000 members, 100,000 conversations of which
//! 1,000 for one member, 1,000,000 direct and 1,000,000 channel messages)
//! and takes measures (a) to (e) of `docs/PLAN.md`. Throwaway.
//!
//! ```text
//! cargo run --release -p disvoice-server --example direct_probe
//! ```
//!
//! The databases live in a temporary folder, deleted at the end; `--dir
//! <folder>` keeps them there and reuses them on the next run.

mod generate;
mod measure;
mod queries;
mod retention;
mod schema;

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use rusqlite::Connection;

use generate::{
    CHANNEL_MESSAGES, DIRECT_MESSAGES, FIRST_CONVERSATION, ME, RETAINED_OUT, TEXT_CHANNELS,
};
use measure::{explain, list_page, ms, repeat, rows};
use queries::*;
use retention::{Model, Reach};

const RUNS: usize = 200;

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let mut kept = None;
    let mut only = String::from("abcde");
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--dir" => kept = Some(PathBuf::from(args.next().context("missing folder")?)),
            "--only" => only = args.next().context("missing measures")?,
            other => bail!("unknown option: {other}"),
        }
    }
    let temporary = tempfile::tempdir()?;
    let dir = kept.unwrap_or_else(|| temporary.path().to_owned());
    std::fs::create_dir_all(&dir)?;
    let full = database(&dir.join("full.db"), true)?;
    let channels = database(&dir.join("channels.db"), false)?;
    println!("# T117 — direct_probe\n");
    let load = std::process::Command::new("uptime").output()?;
    println!(
        "Load at start: {}",
        String::from_utf8_lossy(&load.stdout).trim()
    );
    if only.contains('d') {
        sizes(&full, &channels)?;
    }
    if only.contains('a') {
        list(&full)?;
    }
    if only.contains('b') {
        unread(&full, &channels)?;
    }
    if only.contains('e') {
        layout(&full, &channels)?;
    }
    if only.contains('c') {
        retention_passes(&dir, &full)?;
    }
    let load = std::process::Command::new("uptime").output()?;
    println!(
        "\nLoad at end: {}",
        String::from_utf8_lossy(&load.stdout).trim()
    );
    Ok(())
}

/// Opens the database at `path`, generating and compacting it if needed.
fn database(path: &Path, with_direct: bool) -> Result<Connection> {
    if path.exists() {
        return schema::open(path);
    }
    let start = Instant::now();
    let mut connection = schema::create(path)?;
    generate::build(&mut connection, with_direct)?;
    connection.execute_batch("ANALYZE; PRAGMA wal_checkpoint(TRUNCATE); VACUUM;")?;
    eprintln!(
        "{} built in {:.0} s",
        path.display(),
        start.elapsed().as_secs_f64()
    );
    Ok(connection)
}

fn bytes(connection: &Connection) -> Result<i64> {
    connection.execute_batch("PRAGMA wal_checkpoint(TRUNCATE)")?;
    let pages: i64 = connection.query_row("PRAGMA page_count", [], |r| r.get(0))?;
    let free: i64 = connection.query_row("PRAGMA freelist_count", [], |r| r.get(0))?;
    let size: i64 = connection.query_row("PRAGMA page_size", [], |r| r.get(0))?;
    Ok((pages - free) * size)
}

fn count(connection: &Connection, sql: &str) -> Result<i64> {
    Ok(connection.query_row(sql, [], |r| r.get(0))?)
}

/// (d): bytes per message, base with and without the direct part.
fn sizes(full: &Connection, channels: &Connection) -> Result<()> {
    let (with, without) = (bytes(full)?, bytes(channels)?);
    let per_channel = without as f64 / CHANNEL_MESSAGES as f64;
    let per_direct = (with - without) as f64 / DIRECT_MESSAGES as f64;
    println!("## (d) Size\n");
    for (name, connection) in [("full", full), ("channels only", channels)] {
        let messages = count(connection, "SELECT COUNT(*) FROM messages")?;
        let conversations = count(connection, "SELECT COUNT(*) FROM conversations")?;
        let members = count(connection, "SELECT COUNT(*) FROM conversation_members")?;
        let reads = count(connection, "SELECT COUNT(*) FROM read_states")?;
        println!(
            "- {name}: {:.1} MB, {messages} messages, {conversations} conversations, \
             {members} participants, {reads} read states",
            bytes(connection)? as f64 / 1e6
        );
    }
    println!(
        "- channel message: {per_channel:.0} B; direct message: {per_direct:.0} B; ratio {:.3}\n",
        per_direct / per_channel
    );
    match dbstat(full) {
        Ok(lines) => println!("dbstat (full):\n```\n{lines}```\n"),
        Err(error) => println!("dbstat unavailable: {error}\n"),
    }
    Ok(())
}

fn dbstat(connection: &Connection) -> Result<String> {
    let mut statement = connection.prepare(
        "SELECT name, SUM(pgsize) FROM dbstat GROUP BY name ORDER BY SUM(pgsize) DESC LIMIT 25",
    )?;
    let lines = statement.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))?;
    let mut out = String::new();
    for line in lines {
        let (name, size) = line?;
        out.push_str(&format!("{name:<40} {:>8.1} MB\n", size as f64 / 1e6));
    }
    Ok(out)
}

fn report(
    title: &str,
    connection: &Connection,
    sql: &str,
    run: impl FnMut() -> Result<usize>,
) -> Result<()> {
    report_runs(title, RUNS, connection, sql, run)
}

fn report_runs(
    title: &str,
    runs: usize,
    connection: &Connection,
    sql: &str,
    run: impl FnMut() -> Result<usize>,
) -> Result<()> {
    let (stats, rows) = repeat(runs, run)?;
    println!("- {title}: {stats}, {rows} rows");
    println!("```\n{}```", explain(connection, sql)?);
    Ok(())
}

/// (a): first page of the list of `ME`.
fn list(full: &Connection) -> Result<()> {
    println!("## (a) First page of the conversation list\n");
    let visible = count(
        full,
        &format!("SELECT COUNT(*) FROM conversation_members WHERE user_id = {ME} AND hidden = 0"),
    )?;
    println!("- conversations of ME: 1000, of which {visible} unhidden");
    report("page of 50 + participants", full, LIST_PAGE, || {
        list_page(full, ME)
    })?;
    println!("```\n{}```\n", explain(full, PARTICIPANTS)?);
    Ok(())
}

/// (b): unread counts of `ME` at connection.
fn unread(full: &Connection, channels: &Connection) -> Result<()> {
    println!("## (b) Unread counts at connection\n");
    let with_unread = rows(full, &DIRECT_UNREAD.replace("LIMIT ?2", "LIMIT -1"), [ME])?;
    println!("- conversations of ME with unread messages: {with_unread}");
    report(
        "conversations, 100 most recent",
        full,
        DIRECT_UNREAD,
        || rows(full, DIRECT_UNREAD, [ME, 100]),
    )?;
    report_runs(
        "channels, today's query (full base)",
        20,
        full,
        CHANNEL_UNREAD_TODAY,
        || rows(full, CHANNEL_UNREAD_TODAY, [ME, 0]),
    )?;
    report_runs(
        "channels, today's query (channels only)",
        20,
        channels,
        CHANNEL_UNREAD_TODAY,
        || rows(channels, CHANNEL_UNREAD_TODAY, [ME, 0]),
    )?;
    report(
        "channels, driven by the layout (full base)",
        full,
        CHANNEL_UNREAD_BY_LAYOUT,
        || rows(full, CHANNEL_UNREAD_BY_LAYOUT, [ME, 0]),
    )?;
    println!();
    Ok(())
}

/// (e): layout read, with and without conversations, with and without
/// the partial index.
fn layout(full: &Connection, channels: &Connection) -> Result<()> {
    println!("## (e) Layout read\n");
    let read =
        |c: &Connection| -> Result<usize> { Ok(rows(c, CATEGORIES, [])? + rows(c, LAYOUT, [])?) };
    report("no conversation (channels only)", channels, LAYOUT, || {
        read(channels)
    })?;
    full.execute_batch("DROP INDEX channels_in_layout; ANALYZE channels;")?;
    report(
        "100,000 conversations, no partial index",
        full,
        LAYOUT,
        || read(full),
    )?;
    full.execute_batch(&format!("{}; ANALYZE channels;", schema::LAYOUT_INDEX))?;
    report(
        "100,000 conversations, partial index (0017)",
        full,
        LAYOUT,
        || read(full),
    )?;
    println!();
    Ok(())
}

/// (c): retention passes on copies of the full base.
fn retention_passes(dir: &Path, full: &Connection) -> Result<()> {
    println!("## (c) Retention pass during history reads\n");
    let before: i64 = full.query_row(
        &format!(
            "SELECT m.created_at + 1 FROM messages m JOIN channels c ON c.id = m.channel_id
             WHERE c.place <> 'layout' ORDER BY m.id LIMIT 1 OFFSET {}",
            RETAINED_OUT - 1
        ),
        [],
        |r| r.get(0),
    )?;
    let started = Instant::now();
    let watcher = rows(full, CHANNEL_UNREAD_TODAY, [ME, 0])?;
    println!(
        "- one `unread_counts` of today (per watcher and per batch in `cleanup::store::batch`): {:.1} ms ({watcher} rows)",
        ms(started.elapsed())
    );
    println!(
        "Natural reach:\n```\n{}```",
        explain(full, RETENTION_CANDIDATES)?
    );
    println!("Bounds:\n```\n{}```", explain(full, RETENTION_BOUNDS)?);
    println!(
        "Reach in id order:\n```\n{}```",
        explain(full, RETENTION_CANDIDATES_BY_ID)?
    );
    full.execute_batch("PRAGMA wal_checkpoint(TRUNCATE)")?;
    let places: Vec<i64> = (1..=TEXT_CHANNELS)
        .chain(FIRST_CONVERSATION..FIRST_CONVERSATION + 100)
        .collect();
    let pause = Duration::from_millis(5);
    let now = Duration::ZERO;
    let variants = [
        (
            "natural, whole pass in one job (today), 1000",
            (Model::QueuedWholePass, Reach::Sorted),
            1000,
        ),
        (
            "natural, one job per batch, 1000",
            (Model::Queued { pause: now }, Reach::Sorted),
            1000,
        ),
        (
            "natural, second connection (WAL), 1000",
            (Model::TwoConnections, Reach::Sorted),
            1000,
        ),
        (
            "natural, one job per batch, 500, pause 5 ms",
            (Model::Queued { pause }, Reach::Sorted),
            500,
        ),
        (
            "natural, one job per batch, 100, pause 5 ms",
            (Model::Queued { pause }, Reach::Sorted),
            100,
        ),
        (
            "id order, one job per batch, 1000",
            (Model::Queued { pause: now }, Reach::ById),
            1000,
        ),
        (
            "id order, one job per batch, 500",
            (Model::Queued { pause: now }, Reach::ById),
            500,
        ),
        (
            "id order, one job per batch, 500, pause 5 ms",
            (Model::Queued { pause }, Reach::ById),
            500,
        ),
        (
            "id order, one job per batch, 100",
            (Model::Queued { pause: now }, Reach::ById),
            100,
        ),
    ];
    for (name, model, size) in variants {
        let copy = dir.join("retention.db");
        std::fs::copy(dir.join("full.db"), &copy)?;
        let pass = retention::pass(&copy, model, before, size, &places)?;
        let bounds = pass
            .bounds
            .map(|b| format!("bounds {:.1} ms; ", ms(b)))
            .unwrap_or_default();
        println!(
            "- {name}: {} removed in {:.1} s; {bounds}batches {}; history reads {}",
            pass.removed,
            pass.total.as_secs_f64(),
            pass.batches,
            pass.reads
        );
        for suffix in ["", "-wal", "-shm"] {
            let _ = std::fs::remove_file(dir.join(format!("retention.db{suffix}")));
        }
    }
    Ok(())
}
