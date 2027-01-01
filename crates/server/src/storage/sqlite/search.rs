//! Search index (FTS5 table `message_words`, migration 0008): kept
//! up to date on send and on edit, prefix query with the
//! rights applied before the limit (schema and query measured by T57).
//! Deletion goes through the trigger `message_words_after_delete`.

use disvoice_protocol::{ChannelId, ChatMessage, MessageId};
use disvoice_text::Query;
use rusqlite::{Connection, params};

use super::chat::{MESSAGE_COLUMNS, floor_to_sql, message_from_row, read_row};
use super::{SqliteStore, decode, id_to_sql};
use crate::chat::{SearchReader, searchable_text};
use crate::rights::{HistoryFloor, Searchable};
use crate::storage::StoreError;

/// Indexes message `id` of text `body`: its folded words
/// (`text::index_text`); nothing for a message without a word. To be called in the
/// transaction that writes the message.
pub(super) fn index(connection: &Connection, id: i64, body: &str) -> Result<(), StoreError> {
    let words = disvoice_text::index_text(body);
    if !words.is_empty() {
        connection
            .prepare_cached("INSERT INTO message_words (rowid, words) VALUES (?1, ?2)")?
            .execute(params![id, words])?;
    }
    Ok(())
}

/// Replaces the indexed words of message `id` with those of `body`.
pub(super) fn reindex(connection: &Connection, id: i64, body: &str) -> Result<(), StoreError> {
    connection
        .prepare_cached("DELETE FROM message_words WHERE rowid = ?1")?
        .execute([id])?;
    index(connection, id, body)
}

/// Indexes again message `id` with its text and the names of its files
/// (F245), as they are in the database: called after its files changed. The
/// text is the one the search filters on (`searchable_text`), one source
/// for both.
pub(super) fn refresh(connection: &Connection, id: i64) -> Result<(), StoreError> {
    let sql = format!("{MESSAGE_COLUMNS} WHERE m.id = ?1");
    let mut row = connection.prepare_cached(&sql)?.query_row([id], read_row)?;
    // The preview is not searched: only the text and the file names.
    reindex(connection, id, &searchable_text(&row.take_content()?))
}

/// `MATCH` expression: each word quoted, as a prefix, all
/// required. The words of `Query` contain only letters and
/// digits: an input cannot hijack the syntax.
fn match_expression(query: &Query) -> String {
    let parts: Vec<String> = query
        .words()
        .iter()
        .map(|word| format!("\"{word}\"*"))
        .collect();
    parts.join(" ")
}

/// JSON list of the channels, each with its floor, read by `json_each`.
fn json_floors(channels: &[(ChannelId, HistoryFloor)]) -> String {
    let pairs = channels.iter();
    let pairs = pairs.map(|(id, floor)| format!("[{},{}]", id.get(), floor.get()));
    format!("[{}]", pairs.collect::<Vec<_>>().join(","))
}

/// Identifiers found by the index, rights applied (each channel above its
/// floor), from newest to oldest; FTS5 drives the joins (`CROSS JOIN`), and the
/// floors are read once, then found by their channel: without the type of the
/// `CAST`, SQLite reads them all again for each message found.
const FOUND_IDS: &str = "WITH readable (channel, floor) AS MATERIALIZED
         (SELECT CAST(value ->> 0 AS INTEGER), CAST(value ->> 1 AS INTEGER)
          FROM json_each(?4))
     SELECT w.rowid
     FROM message_words w CROSS JOIN messages s ON s.id = w.rowid
     CROSS JOIN readable r ON r.channel = s.channel_id AND s.id > r.floor
     WHERE w.message_words MATCH ?1 AND w.rowid < ?2 AND w.rowid > ?3
     ORDER BY w.rowid DESC LIMIT ?5";

impl SearchReader for SqliteStore {
    fn search_messages(
        &self,
        query: &Query,
        within: &Searchable,
        before: Option<MessageId>,
        limit: usize,
    ) -> Result<Vec<ChatMessage>, StoreError> {
        let sql = format!("{MESSAGE_COLUMNS} WHERE m.id IN ({FOUND_IDS}) ORDER BY m.id DESC");
        let before = before.map_or(Ok(i64::MAX), id_to_sql)?;
        let lowest = floor_to_sql(within.common_floor())?;
        let limit = decode(i64::try_from(limit))?;
        let mut statement = self.connection.prepare_cached(&sql)?;
        let values = params![
            match_expression(query),
            before,
            lowest,
            json_floors(within.channels()),
            limit
        ];
        let rows = statement.query_map(values, read_row)?;
        let around = self.surroundings()?;
        rows.map(|row| message_from_row(row?, &around)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn match_expression_quotes_each_prefix() {
        let query = Query::new("Été, \"chat\" OR x NEAR(a b)");
        assert_eq!(
            match_expression(&query),
            "\"ete\"* \"chat\"* \"or\"* \"near\"*"
        );
    }

    /// A frequent word of a channel that the reader does not see must not cost
    /// as many readings as messages times channels.
    #[test]
    fn the_floors_are_found_by_an_index() {
        let store = SqliteStore::open_in_memory().unwrap();
        let sql = format!("EXPLAIN QUERY PLAN {FOUND_IDS}");
        let mut plan = store.connection.prepare(&sql).unwrap();
        let steps = plan.query_map(params!["a", 9, 0, "[[1,0]]", 26], |row| row.get(3));
        let steps: Vec<String> = steps.unwrap().collect::<Result<_, _>>().unwrap();
        let floors = steps.iter().find(|step| step.starts_with("SEARCH r "));
        assert!(
            floors.is_some_and(|step| step.contains("INDEX")),
            "{steps:?}"
        );
    }

    #[test]
    fn channel_lists_are_json_arrays() {
        let channel = |id| ChannelId::new(id).unwrap();
        let floors = [
            (channel(3), HistoryFloor::new(7)),
            (channel(12), HistoryFloor::BEGINNING),
        ];
        assert_eq!(json_floors(&floors), "[[3,7],[12,0]]");
        assert_eq!(json_floors(&[]), "[]");
    }
}
