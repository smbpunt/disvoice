//! Tools for the tests of the offline members and of the bans (F584, F586):
//! their pages, whole lists, and what an admin hears.

#![allow(dead_code)]

use std::path::Path;
use std::time::Duration;

use disvoice_protocol::{
    Ban, BanCursor, BanDuration, ClientMessage, ErrorCode, HistoryState, MemberEvent, MemberFilter,
    MemberQuery, MemberRequest, OfflineCursor, OfflineMember, PublicKey, ServerMessage, UserId,
};

use crate::files_common::Session;

/// Time for what a hidden action would wrongly tell to arrive: by design,
/// nothing says that nothing comes.
pub const SETTLE: Duration = Duration::from_millis(250);

/// A page received.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listed<T> {
    pub rows: Vec<T>,
    pub total: u64,
    pub state: HistoryState,
}

fn query(text: Option<&str>) -> Option<MemberQuery> {
    text.map(|text| MemberQuery::new(text).unwrap())
}

pub fn ask_offline(text: Option<&str>, after: Option<OfflineCursor>) -> ClientMessage {
    let query = query(text);
    ClientMessage::Members(MemberRequest::FetchOfflineMembers {
        query,
        filter: MemberFilter::Everyone,
        after,
    })
}

pub fn ask_bans(text: Option<&str>, after: Option<BanCursor>) -> ClientMessage {
    let query = query(text);
    ClientMessage::Members(MemberRequest::FetchBans { query, after })
}

/// A page of the offline members.
pub async fn offline_page(
    session: &mut Session,
    text: Option<&str>,
    after: Option<OfflineCursor>,
) -> Result<Listed<OfflineMember>, ErrorCode> {
    session.ask(ask_offline(text, after)).await.0?;
    loop {
        if let ServerMessage::Members(MemberEvent::OfflineMembers {
            members,
            total,
            state,
            ..
        }) = session.next().await
        {
            return Ok(Listed {
                rows: members.into_inner(),
                total: total.get(),
                state,
            });
        }
    }
}

/// A page of the bans.
pub async fn bans_page(
    session: &mut Session,
    text: Option<&str>,
    after: Option<BanCursor>,
) -> Result<Listed<Ban>, ErrorCode> {
    session.ask(ask_bans(text, after)).await.0?;
    loop {
        if let ServerMessage::Members(MemberEvent::Bans {
            bans, total, state, ..
        }) = session.next().await
        {
            return Ok(Listed {
                rows: bans.into_inner(),
                total: total.get(),
                state,
            });
        }
    }
}

/// Nicknames of the first page of the offline members.
pub async fn offline_names(session: &mut Session, text: Option<&str>) -> Vec<String> {
    let page = offline_page(session, text, None).await.unwrap();
    assert_eq!(page.total, page.rows.len() as u64, "one page");
    let names = page.rows.iter().map(|m| m.nickname.as_str().to_owned());
    names.collect()
}

/// `last_seen` of this member, if they are on the first page.
pub async fn last_seen(session: &mut Session, user: UserId) -> Option<Option<i64>> {
    let page = offline_page(session, None, None).await.unwrap();
    let found = page.rows.iter().find(|member| member.user_id == user);
    found.map(|member| member.last_seen.map(|at| at.0))
}

pub fn is_members_changed(message: &ServerMessage) -> bool {
    *message == ServerMessage::Members(MemberEvent::MembersChanged)
}

/// How many times `messages` say that the members changed.
pub fn changes(messages: &[ServerMessage]) -> usize {
    messages.iter().filter(|m| is_members_changed(m)).count()
}

/// Everything told to `session` until now, once what was going to be told
/// had the time to be.
pub async fn heard(session: &mut Session) -> Vec<ServerMessage> {
    tokio::time::sleep(SETTLE).await;
    // Nobody has this number.
    let user_id = UserId::new(999_999).unwrap();
    let fence = ClientMessage::Kick { user_id };
    let (refused, before) = session.ask(fence).await;
    assert!(refused.is_err());
    before
}

pub fn ban(user_id: UserId) -> ClientMessage {
    ClientMessage::Ban {
        user_id,
        duration: BanDuration::Permanent,
    }
}

pub fn unban(public_key: PublicKey) -> ClientMessage {
    ClientMessage::Unban { public_key }
}

/// Runs `sql` in the database of a server, running or not.
pub fn execute(data: &Path, sql: &str) {
    let file = rusqlite::Connection::open(data.join("disvoice.sqlite")).unwrap();
    file.execute_batch(sql).unwrap();
}

/// Adds `count` members never connected since, named `old<n>`, last seen at
/// `at(n)`.
pub fn seed_members(data: &Path, count: u32, at: impl Fn(u32) -> Option<i64>) {
    let mut sql = String::from("BEGIN;");
    for n in 1..=count {
        let date = at(n).map_or("NULL".to_owned(), |at| at.to_string());
        sql += &format!(
            "INSERT INTO users (public_key, nickname, nickname_key, created_at, last_seen_at)
             VALUES (X'{n:064x}', 'old{n}', 'old{n}', 0, {date});"
        );
    }
    execute(data, &(sql + "COMMIT;"));
}
