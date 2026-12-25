//! Mentions of a message (`message_mentions`, `mentions_everyone`) and the
//! spans of its `@nickname` (`mention_spans`, F281): the spans keep the
//! identity, the nickname is joined at each reading.

use disvoice_protocol::{MentionSet, MentionedUsers, UserId};
use rusqlite::{Connection, params};

use crate::chat::{Resolution, SpanPlace};
use crate::storage::StoreError;
use crate::storage::sqlite::{decode, id_from_sql, id_to_sql};

/// Mentions as in the database: `@tous`, or the identifiers separated by
/// commas.
pub(super) fn from_sql(
    everyone: bool,
    mentioned: Option<String>,
) -> Result<MentionSet, StoreError> {
    if everyone {
        return Ok(MentionSet::Everyone);
    }
    let users = mentioned
        .iter()
        .flat_map(|list| list.split(','))
        .map(|id| id_from_sql(decode(id.parse::<i64>())?))
        .collect::<Result<Vec<UserId>, StoreError>>()?;
    Ok(MentionSet::Users {
        users: decode(MentionedUsers::new(users))?,
    })
}

/// Replaces the mentions of message `id` and writes its spans, in the
/// transaction opened by the caller. A new message has no span yet, and
/// `update_message` has removed those of the old text.
pub(super) fn write(
    transaction: &Connection,
    id: i64,
    resolution: &Resolution,
) -> Result<(), StoreError> {
    transaction
        .prepare_cached("DELETE FROM message_mentions WHERE message_id = ?1")?
        .execute([id])?;
    let (everyone, users) = match &resolution.mentions {
        MentionSet::Everyone => (true, &[][..]),
        MentionSet::Users { users } => (false, users.as_slice()),
    };
    transaction
        .prepare_cached("UPDATE messages SET mentions_everyone = ?2 WHERE id = ?1")?
        .execute(params![id, everyone])?;
    let mut insert = transaction
        .prepare_cached("INSERT INTO message_mentions (message_id, user_id) VALUES (?1, ?2)")?;
    for user in users {
        insert.execute(params![id, id_to_sql(*user)?])?;
    }
    insert_spans(transaction, id, &resolution.spans)?;
    Ok(())
}

/// Writes the spans of message `id`, ranked by increasing `start`; also
/// used by migration 0014.
pub(in crate::storage) fn insert_spans(
    connection: &Connection,
    id: i64,
    spans: &[SpanPlace],
) -> rusqlite::Result<()> {
    let mut insert = connection.prepare_cached(
        "INSERT INTO mention_spans (message_id, rank, start, length, user_id)
         VALUES (?1, ?2, ?3, ?4, ?5)",
    )?;
    for (rank, span) in (0_i64..).zip(spans) {
        insert.execute(params![
            id,
            rank,
            sql_integer(span.start.get())?,
            sql_integer(span.length.get())?,
            sql_integer(span.user_id.get())?
        ])?;
    }
    Ok(())
}

/// Bounded value as an SQLite integer.
fn sql_integer(value: u64) -> rusqlite::Result<i64> {
    i64::try_from(value).map_err(|error| rusqlite::Error::ToSqlConversionFailure(Box::new(error)))
}
