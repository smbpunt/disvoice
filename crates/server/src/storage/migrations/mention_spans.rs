//! Rust step of migration 0014: the spans of the mentions already kept.
//!
//! Only the users of `message_mentions` get spans, found in the text under
//! the nickname they carry on the day of the migration, by the same
//! resolution as a new message (`chat::resolve`), every known nickname
//! competing for the longest match. A mention whose nickname
//! changed since stays a mention without span; nobody the message did not
//! mention gets one (F282).
//!
//! The step never stops the server from starting: a user whose stored
//! nickname breaks the rules is not a candidate, and a message whose spans
//! the protocol would refuse gets none.

use disvoice_protocol::{MentionSpan, MentionSpans, MessageBody, MessageContent, Nickname, UserId};
use rusqlite::Transaction;

use crate::chat::{Mentionable, SpanPlace, resolve};
use crate::storage::sqlite::insert_spans;

/// A message with mentions: its text, its author and the users it
/// mentions.
struct Mentioning {
    id: i64,
    body: String,
    author: Option<UserId>,
    mentioned: Vec<UserId>,
}

/// Computes and writes the spans of every message that mentions users.
/// Every known nickname is a candidate, so that the longest one still wins
/// as when the message was sent; only the spans of the users it mentions
/// are kept. Each nickname is folded again for each message: `resolve`
/// stays the only resolution.
pub(super) fn span_existing_mentions(transaction: &Transaction<'_>) -> rusqlite::Result<()> {
    let directory = known_users(transaction)?;
    let known: Vec<Mentionable<'_>> = directory
        .iter()
        .map(|(user_id, nickname)| Mentionable {
            user_id: *user_id,
            nickname,
            can_read: true,
        })
        .collect();
    for message in mentioning_messages(transaction)? {
        let Some(author) = message.author else {
            continue;
        };
        let mut spans = resolve(&message.body, author, false, &known).spans;
        spans.retain(|span| message.mentioned.contains(&span.user_id));
        if accepted(&message.body, &spans, &directory) {
            insert_spans(transaction, message.id, &spans)?;
        }
    }
    Ok(())
}

/// Would the protocol accept these spans on this text, with the current
/// nicknames? Otherwise the message would become unreadable.
fn accepted(body: &str, spans: &[SpanPlace], directory: &[(UserId, Nickname)]) -> bool {
    let named: Option<Vec<MentionSpan>> = spans
        .iter()
        .map(|span| {
            let (_, nickname) = directory.iter().find(|(id, _)| *id == span.user_id)?;
            Some(MentionSpan {
                start: span.start,
                length: span.length,
                user_id: span.user_id,
                nickname: nickname.clone(),
            })
        })
        .collect();
    let (Some(named), Ok(body)) = (named, MessageBody::new(body)) else {
        return false;
    };
    MentionSpans::new(named)
        .and_then(|spans| MessageContent::text(body).with_mention_spans(spans))
        .is_ok()
}

/// Every user whose nickname follows the rules, with the nickname they
/// carry today.
fn known_users(transaction: &Transaction<'_>) -> rusqlite::Result<Vec<(UserId, Nickname)>> {
    let mut read = transaction.prepare("SELECT id, nickname FROM users ORDER BY id")?;
    let mut users = Vec::new();
    let mut rows = read.query([])?;
    while let Some(row) = rows.next()? {
        let nickname = Nickname::new(row.get::<_, String>(1)?).ok();
        if let (Some(id), Some(nickname)) = (user_id(row.get(0)?), nickname) {
            users.push((id, nickname));
        }
    }
    Ok(users)
}

/// Messages that mention users, by increasing identifier.
fn mentioning_messages(transaction: &Transaction<'_>) -> rusqlite::Result<Vec<Mentioning>> {
    let mut read = transaction.prepare(
        "SELECT m.id, m.body, m.author_id, mm.user_id
         FROM message_mentions mm JOIN messages m ON m.id = mm.message_id
         ORDER BY m.id, mm.user_id",
    )?;
    let mut messages: Vec<Mentioning> = Vec::new();
    let mut rows = read.query([])?;
    while let Some(row) = rows.next()? {
        let id: i64 = row.get(0)?;
        let mentioned = user_id(row.get(3)?);
        match messages.last_mut() {
            Some(last) if last.id == id => last.mentioned.extend(mentioned),
            Some(_) | None => messages.push(Mentioning {
                id,
                body: row.get(1)?,
                author: user_id(row.get(2)?),
                mentioned: mentioned.into_iter().collect(),
            }),
        }
    }
    Ok(messages)
}

/// Identifier of the database, if valid.
fn user_id(id: i64) -> Option<UserId> {
    UserId::new(u64::try_from(id).ok()?).ok()
}
