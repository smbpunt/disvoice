//! Index overhead measured on the database alone, like T57: the same
//! instructions as the server (`text::index_text`, then the insertion into
//! `message_words`), without network, in alternating transactions with and without
//! index.

use std::path::Path;
use std::time::Instant;

use anyhow::Result;
use rusqlite::{Connection, params};

use crate::corpus::{Generator, Rng, SEED};
use crate::measure::{ms, percentile};

/// One send in one transaction: the message, then its words if `indexed`.
fn insert(
    connection: &mut Connection,
    channel: i64,
    author: i64,
    body: &str,
    indexed: bool,
) -> Result<i64> {
    let tx = connection.transaction()?;
    tx.prepare_cached(
        "INSERT INTO messages (channel_id, author_id, body, created_at) VALUES (?1, ?2, ?3, 0)",
    )?
    .execute(params![channel, author, body])?;
    let id = tx.last_insert_rowid();
    if indexed {
        let words = disvoice_text::index_text(body);
        if !words.is_empty() {
            tx.prepare_cached("INSERT INTO message_words (rowid, words) VALUES (?1, ?2)")?
                .execute(params![id, words])?;
        }
    }
    tx.commit()?;
    Ok(id)
}

/// Medians (ms) of a send without then with index, over `count` sends of
/// each kind alternated; the messages of the measurement are removed afterwards.
pub(crate) fn send_overhead(
    path: &Path,
    channel: i64,
    author: i64,
    count: usize,
) -> Result<(f64, f64)> {
    let mut connection = Connection::open(path)?;
    connection.pragma_update(None, "foreign_keys", true)?;
    connection.pragma_update(None, "journal_mode", "WAL")?;
    connection.pragma_update(None, "synchronous", "NORMAL")?;
    let generator = Generator::new(SEED);
    let mut rng = Rng::new(4321);
    let (mut plain, mut indexed, mut ids) = (Vec::new(), Vec::new(), Vec::new());
    for i in 0..count * 2 {
        let body = generator.message(&mut rng);
        let with_index = i % 2 == 1;
        let started = Instant::now();
        ids.push(insert(&mut connection, channel, author, &body, with_index)?);
        let took = ms(started.elapsed());
        if with_index {
            indexed.push(took)
        } else {
            plain.push(took)
        }
    }
    for id in ids {
        connection.execute("DELETE FROM messages WHERE id = ?1", [id])?;
    }
    Ok((percentile(&plain, 0.5), percentile(&indexed, 0.5)))
}
