//! Search index (FTS5 table `message_words`, migration 0008): kept
//! up to date on send and on edit, prefix query with the
//! rights applied before the limit (schema and query measured by T57).
//! Deletion goes through the trigger `message_words_after_delete`.

use disvoice_protocol::{ChannelId, ChatMessage, FeatureState, MessageId};
use disvoice_text::Query;
use rusqlite::{Connection, params};

use super::chat::{MESSAGE_COLUMNS, floor_to_sql, message_from_row, read_row};
use super::{SqliteStore, decode, id_to_sql};
use crate::chat::{SearchReader, searchable_text};
use crate::rights::Searchable;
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
    let row = connection.prepare_cached(&sql)?.query_row([id], read_row)?;
    // The preview is not searched: only the text and the file names.
    let message = message_from_row(row, FeatureState::Disabled)?;
    reindex(connection, id, &searchable_text(&message.content))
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

/// JSON list of channel identifiers, read by `json_each`.
fn json_ids(channels: &[ChannelId]) -> String {
    let ids: Vec<String> = channels.iter().map(|id| id.get().to_string()).collect();
    format!("[{}]", ids.join(","))
}

/// Identifiers found by the index, rights applied (full channels,
/// "since arrival" channels above the floor), from newest to
/// oldest; FTS5 drives the join (`CROSS JOIN`).
const FOUND_IDS: &str = "SELECT w.rowid
     FROM message_words w CROSS JOIN messages s ON s.id = w.rowid
     WHERE w.message_words MATCH ?1 AND w.rowid < ?2 AND w.rowid > ?3
       AND (s.channel_id IN (SELECT value FROM json_each(?4))
            OR (s.channel_id IN (SELECT value FROM json_each(?5)) AND s.id > ?6))
     ORDER BY w.rowid DESC LIMIT ?7";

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
        let lowest = floor_to_sql(within.common_floor().unwrap_or_default())?;
        let floor = floor_to_sql(within.floor)?;
        let limit = decode(i64::try_from(limit))?;
        let mut statement = self.connection.prepare_cached(&sql)?;
        let values = params![
            match_expression(query),
            before,
            lowest,
            json_ids(&within.full),
            json_ids(&within.since_join),
            floor,
            limit
        ];
        let rows = statement.query_map(values, read_row)?;
        let previews = self.preview_state()?;
        rows.map(|row| message_from_row(row?, previews)).collect()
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

    #[test]
    fn channel_lists_are_json_arrays() {
        let ids = [ChannelId::new(3).unwrap(), ChannelId::new(12).unwrap()];
        assert_eq!(json_ids(&ids), "[3,12]");
        assert_eq!(json_ids(&[]), "[]");
    }
}
