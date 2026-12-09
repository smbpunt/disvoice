//! Index de recherche (table FTS5 `message_words`, migration 0008) : tenue
//! à jour à l'envoi et à la modification, requête par préfixes avec les
//! droits appliqués avant la limite (schéma et requête mesurés par T57).
//! La suppression passe par le trigger `message_words_after_delete`.

use disvoice_protocol::{ChannelId, ChatMessage, MessageId};
use disvoice_text::Query;
use rusqlite::{Connection, params};

use super::chat::{MESSAGE_COLUMNS, floor_to_sql, message_from_row, read_row};
use super::{SqliteStore, decode, id_to_sql};
use crate::chat::SearchReader;
use crate::rights::Searchable;
use crate::storage::StoreError;

/// Indexe le message `id` de texte `body` : ses mots pliés
/// (`text::index_text`) ; rien pour un message sans mot. À appeler dans la
/// transaction qui écrit le message.
pub(super) fn index(connection: &Connection, id: i64, body: &str) -> Result<(), StoreError> {
    let words = disvoice_text::index_text(body);
    if !words.is_empty() {
        connection
            .prepare_cached("INSERT INTO message_words (rowid, words) VALUES (?1, ?2)")?
            .execute(params![id, words])?;
    }
    Ok(())
}

/// Remplace les mots indexés du message `id` par ceux de `body`.
pub(super) fn reindex(connection: &Connection, id: i64, body: &str) -> Result<(), StoreError> {
    connection
        .prepare_cached("DELETE FROM message_words WHERE rowid = ?1")?
        .execute([id])?;
    index(connection, id, body)
}

/// Expression `MATCH` : chaque mot entre guillemets, en préfixe, tous
/// requis. Les mots de `Query` ne contiennent que des lettres et des
/// chiffres : une saisie ne peut pas détourner la syntaxe.
fn match_expression(query: &Query) -> String {
    let parts: Vec<String> = query
        .words()
        .iter()
        .map(|word| format!("\"{word}\"*"))
        .collect();
    parts.join(" ")
}

/// Liste JSON d'identifiants de canaux, lue par `json_each`.
fn json_ids(channels: &[ChannelId]) -> String {
    let ids: Vec<String> = channels.iter().map(|id| id.get().to_string()).collect();
    format!("[{}]", ids.join(","))
}

/// Identifiants trouvés par l'index, droits appliqués (canaux complets,
/// canaux « depuis l'arrivée » au-dessus du plancher), du plus récent au
/// plus ancien ; FTS5 pilote la jointure (`CROSS JOIN`).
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
        rows.map(|row| message_from_row(row?)).collect()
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
