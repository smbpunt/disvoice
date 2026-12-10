//! Rust step of migration 0008: index the existing messages.

use rusqlite::{Transaction, params};

/// Fills the search index with the folded words of each existing
/// message (`text::index_text`, no row for a message without a word),
/// then compacts it once (`optimize`). It is the only `optimize` of the
/// server: neither at startup nor on a timer, it would block the database
/// thread (T57 measurement).
pub(super) fn index_existing_messages(transaction: &Transaction<'_>) -> rusqlite::Result<()> {
    let mut read = transaction.prepare("SELECT id, body FROM messages ORDER BY id")?;
    let mut insert =
        transaction.prepare("INSERT INTO message_words (rowid, words) VALUES (?1, ?2)")?;
    let mut rows = read.query([])?;
    while let Some(row) = rows.next()? {
        let id: i64 = row.get(0)?;
        let body: String = row.get(1)?;
        let words = disvoice_text::index_text(&body);
        if !words.is_empty() {
            insert.execute(params![id, words])?;
        }
    }
    transaction.execute(
        "INSERT INTO message_words (message_words) VALUES ('optimize')",
        [],
    )?;
    Ok(())
}
