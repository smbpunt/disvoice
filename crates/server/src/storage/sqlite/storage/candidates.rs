//! Messages a cleanup may remove (F256, F258), read by date.

use disvoice_protocol::{ChannelId, Timestamp};
use rusqlite::{OptionalExtension, Row, ToSql, named_params};

use super::{bytes, id_from_sql, id_to_sql};
use crate::cleanup::{Candidate, CleanupReader, Cursor, Page, RETENTION_SCAN, Reach, Reading};
use crate::storage::{SqliteStore, StoreError};

/// Reach of the retention of a channel, up to a last message included: those
/// that would only lose their files are looked up among the files.
const RETENTION: &str = "m.channel_id = :channel
     AND (m.created_at, m.id) <= (:last_date, :last_id)
     AND (m.created_at < :messages_before
          OR EXISTS (SELECT 1 FROM attachments f WHERE f.message_id = m.id))";

/// Last message a page of a retention looks at, if it is not the last one
/// old enough.
const LAST_LOOKED_AT: &str = "SELECT m.created_at, m.id FROM messages m
     WHERE m.channel_id = :channel AND m.created_at < :before
       AND (m.created_at, m.id) > (:after_date, :after_id)
     ORDER BY m.created_at, m.id LIMIT 1 OFFSET :skipped";

/// Reach of the old messages of the conversations.
const CONVERSATIONS_BEFORE: &str =
    "m.channel_id IN (SELECT id FROM channels WHERE place <> 'layout')
     AND m.created_at < :before";

/// Messages `m` chosen by a reach (`{reach}`, a condition), within a page.
/// By date, then by id: this is the order of `messages_by_channel_date`, so
/// that a page of a channel starts where the previous one ended, reads only
/// messages old enough and sorts nothing. By id alone, SQLite either reads
/// the whole channel to find nothing, or sorts what is left at each page.
fn chosen_sql(reach: &str) -> String {
    format!(
        "SELECT m.id FROM messages m
         WHERE {reach} AND (m.created_at, m.id) > (:after_date, :after_id)
         ORDER BY m.created_at, m.id LIMIT :size"
    )
}

/// The messages of [`chosen_sql`] with their pin and text, one row per file
/// (or one row without file).
fn candidates_sql(reach: &str) -> String {
    let chosen = chosen_sql(reach);
    format!(
        "WITH chosen AS ({chosen})
         SELECT m.id, m.channel_id, m.created_at, p.message_id IS NOT NULL,
                m.body <> '', a.id, a.size
         FROM chosen c
         JOIN messages m ON m.id = c.id
         LEFT JOIN pins p ON p.message_id = m.id
         LEFT JOIN attachments a ON a.message_id = m.id
         ORDER BY m.created_at, m.id, a.rank"
    )
}

/// One row of [`candidates_sql`].
type CandidateRow = (i64, i64, i64, bool, bool, Option<i64>, Option<i64>);

fn candidate_row(row: &Row<'_>) -> rusqlite::Result<CandidateRow> {
    Ok((
        row.get(0)?,
        row.get(1)?,
        row.get(2)?,
        row.get(3)?,
        row.get(4)?,
        row.get(5)?,
        row.get(6)?,
    ))
}

/// Groups the rows, those of a message side by side, into candidates.
fn group(rows: Vec<CandidateRow>) -> Result<Vec<Candidate>, StoreError> {
    let mut candidates: Vec<Candidate> = Vec::new();
    for (id, channel, created_at, pinned, has_text, file, size) in rows {
        let id = id_from_sql(id)?;
        if candidates.last().is_none_or(|last| last.id != id) {
            candidates.push(Candidate {
                id,
                channel: id_from_sql(channel)?,
                created_at: Timestamp(created_at),
                pinned,
                has_text,
                files: Vec::new(),
            });
        }
        if let (Some(file), Some(size), Some(last)) = (file, size, candidates.last_mut()) {
            last.files.push((id_from_sql(file)?, bytes(size)?));
        }
    }
    Ok(candidates)
}

/// Place of a page in the order of a reading, as SQLite compares it.
fn bounds(after: Option<Cursor>) -> Result<(i64, i64), StoreError> {
    after.map_or(Ok((i64::MIN, 0)), |after| {
        Ok((after.created_at.0, id_to_sql(after.id)?))
    })
}

impl SqliteStore {
    /// Messages of `page` chosen by `reach`, whose own values are `params`.
    fn choose(
        &self,
        reach: &str,
        page: Page,
        params: &[(&str, &dyn ToSql)],
    ) -> Result<Vec<Candidate>, StoreError> {
        let (after_date, after_id) = bounds(page.after)?;
        // A negative limit is no limit in SQLite.
        let size = page
            .size
            .map_or(-1, |size| i64::try_from(size).unwrap_or(-1));
        let window = named_params! {
            ":after_date": after_date,
            ":after_id": after_id,
            ":size": size,
        };
        let mut statement = self.connection.prepare(&candidates_sql(reach))?;
        let rows = statement.query_map(&[params, window].concat()[..], candidate_row)?;
        group(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    /// Where a page of the retention of `channel` stops looking, although
    /// older messages than `before` follow; `None`: it looks at them all.
    fn last_looked_at(
        &self,
        channel: ChannelId,
        before: Timestamp,
        page: Page,
    ) -> Result<Option<Cursor>, StoreError> {
        if page.size.is_none() {
            return Ok(None);
        }
        let (after_date, after_id) = bounds(page.after)?;
        let mut statement = self.connection.prepare(LAST_LOOKED_AT)?;
        let last: Option<(i64, i64)> = statement
            .query_row(
                named_params! {
                    ":channel": id_to_sql(channel)?,
                    ":before": before.0,
                    ":after_date": after_date,
                    ":after_id": after_id,
                    ":skipped": RETENTION_SCAN - 1,
                },
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        last.map(|(date, id)| {
            Ok(Cursor {
                created_at: Timestamp(date),
                id: id_from_sql(id)?,
            })
        })
        .transpose()
    }

    /// Reading of [`Reach::Retention`].
    fn retention(
        &self,
        channel: ChannelId,
        (before, messages_before): (Timestamp, Option<Timestamp>),
        page: Page,
    ) -> Result<Reading, StoreError> {
        let last = self.last_looked_at(channel, before, page)?;
        let (last_date, last_id) = match last {
            Some(last) => (last.created_at.0, id_to_sql(last.id)?),
            None => (before.0.saturating_sub(1), i64::MAX),
        };
        let messages = self.choose(
            RETENTION,
            page,
            named_params! {
                ":channel": id_to_sql(channel)?,
                ":last_date": last_date,
                ":last_id": last_id,
                // Kept forever: no message is before.
                ":messages_before": messages_before.map_or(i64::MIN, |at| at.0),
            },
        )?;
        let reading = Reading::of(messages, page);
        Ok(Reading {
            next: reading.next.or(last),
            ..reading
        })
    }
}

impl CleanupReader for SqliteStore {
    fn candidates(&self, reach: Reach, page: Page) -> Result<Reading, StoreError> {
        let messages = match reach {
            Reach::Nothing => Vec::new(),
            Reach::Channel(channel) => self.choose(
                "m.channel_id = :channel",
                page,
                named_params! { ":channel": id_to_sql(channel)? },
            )?,
            Reach::Retention {
                channel,
                before,
                messages_before,
            } => return self.retention(channel, (before, messages_before), page),
            Reach::FilesBefore(before) => self.choose(
                "m.created_at < :before
                 AND EXISTS (SELECT 1 FROM attachments f WHERE f.message_id = m.id)
                 AND EXISTS (SELECT 1 FROM channels c
                             WHERE c.id = m.channel_id AND c.place = 'layout')",
                page,
                named_params! { ":before": before.0 },
            )?,
            Reach::File(file) => self.choose(
                "m.id = (SELECT message_id FROM attachments WHERE id = :file)",
                page,
                named_params! { ":file": id_to_sql(file)? },
            )?,
            // The reach chosen by T117 (c): the old messages of every
            // conversation, page after page, through `messages_by_channel_date`.
            Reach::Conversations(before) => self.choose(
                CONVERSATIONS_BEFORE,
                page,
                named_params! { ":before": before.0 },
            )?,
        };
        Ok(Reading::of(messages, page))
    }
}

#[cfg(test)]
mod tests;
