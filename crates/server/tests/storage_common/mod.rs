//! Tools for the storage tests: a server with a test clock and short
//! retention passes, and the storage requests of an admin.

#![allow(dead_code)]

use std::net::SocketAddr;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use crate::common::start;
use disvoice_protocol::{
    ApplyCleanup, ChannelId, ChatMessage, CleanupAction, CleanupCount, CleanupTarget,
    ClientMessage, DeletionPolicy, ErrorCode, FileRequest, History, MaxFileSize, MessageId,
    QuotaBytes, Retention, ServerMessage, SettingValue, StorageLimits, StorageReport, Timestamp,
    UserId,
};
use disvoice_server::{Config, ManualClock, RunningServer, ServerOptions};

use crate::common::settings::{agreeing, set_in};
use crate::files_common::Session;

/// Start of the test clock.
pub const START: Timestamp = Timestamp(1_000_000_000);
/// Seconds in a day and in an hour.
pub const DAY: i64 = 24 * 60 * 60;
pub const HOUR: i64 = 60 * 60;
/// Period of the retention passes in the tests.
pub const PASS: Duration = Duration::from_millis(100);

/// Server with a manual clock and a retention pass every `PASS`.
pub async fn start_server(config: Config, data: &Path) -> (RunningServer, Arc<ManualClock>) {
    start_server_at(config, data, START, PASS).await
}

/// Same, the clock starting at `at`, a retention pass every `period` (zero:
/// only at startup and on request).
pub async fn start_server_at(
    config: Config,
    data: &Path,
    at: Timestamp,
    period: Duration,
) -> (RunningServer, Arc<ManualClock>) {
    let clock = Arc::new(ManualClock::new(at));
    let options = ServerOptions {
        clock: clock.clone(),
        retention_interval: period,
        ..ServerOptions::new(config, data.to_path_buf())
    };
    (start(options).await.expect("server start"), clock)
}

/// Sends a storage request; the refusal, if any.
pub async fn ask(session: &mut Session, request: FileRequest) -> Result<(), ErrorCode> {
    session.ask(ClientMessage::Files(request)).await.0
}

/// Limits with these quotas and the default maximum size.
pub fn quotas(total: Option<u64>, member: Option<u64>) -> StorageLimits {
    StorageLimits {
        max_file_bytes: MaxFileSize::new(disvoice_protocol::DEFAULT_MAX_FILE_BYTES).unwrap(),
        total_quota_bytes: total.map(|bytes| QuotaBytes::new(bytes).unwrap()),
        member_quota_bytes: member.map(|bytes| QuotaBytes::new(bytes).unwrap()),
        alert_percent: disvoice_protocol::AlertPercent::DEFAULT,
    }
}

/// `set_storage_limits`.
pub async fn set_limits(session: &mut Session, limits: StorageLimits) -> Result<(), ErrorCode> {
    ask(session, FileRequest::SetStorageLimits(limits.into())).await
}

/// How long this channel keeps its files and its messages, agreed to where it
/// is shorter (F614).
pub async fn set_retention(
    session: &mut Session,
    channel_id: ChannelId,
    (keep_files, keep_messages): (Retention, Retention),
) -> Result<(), ErrorCode> {
    for value in [
        SettingValue::KeepFiles { keep_files },
        SettingValue::KeepMessages { keep_messages },
    ] {
        let request = set_in(channel_id, value);
        match session.ask(request.clone()).await.0 {
            Err(ErrorCode::ConfirmationRequired { impact }) => {
                session.ask(agreeing(request, impact.id)).await.0?;
            }
            answer => answer?,
        }
    }
    Ok(())
}

/// `plan_cleanup`: what it would remove.
pub async fn plan(session: &mut Session, target: CleanupTarget) -> Result<CleanupCount, ErrorCode> {
    ask(session, FileRequest::PlanCleanup { target }).await?;
    let ServerMessage::CleanupPlan(report) = session
        .wait_for(|m| matches!(m, ServerMessage::CleanupPlan(_)))
        .await
    else {
        unreachable!()
    };
    assert_eq!(report.target, target);
    Ok(report.count)
}

/// `apply_cleanup` with deletions allowed: what left.
pub async fn apply(
    session: &mut Session,
    target: CleanupAction,
) -> Result<CleanupCount, ErrorCode> {
    let request = ApplyCleanup {
        target,
        deletions: DeletionPolicy::Allow,
    };
    ask(session, FileRequest::ApplyCleanup(request)).await?;
    let ServerMessage::CleanupApplied(report) = session
        .wait_for(|m| matches!(m, ServerMessage::CleanupApplied(_)))
        .await
    else {
        unreachable!()
    };
    assert_eq!(report.target, CleanupTarget::from(target));
    Ok(report.count)
}

/// `apply_cleanup` with deletions allowed: everything received up to its
/// `cleanup_applied`, which is last.
pub async fn apply_seen(session: &mut Session, target: CleanupAction) -> Vec<ServerMessage> {
    let request = ApplyCleanup {
        target,
        deletions: DeletionPolicy::Allow,
    };
    let (result, mut seen) = session
        .ask(ClientMessage::Files(FileRequest::ApplyCleanup(request)))
        .await;
    result.unwrap();
    seen.extend(until(session, |m| matches!(m, ServerMessage::CleanupApplied(_))).await);
    seen
}

/// `fetch_storage`.
pub async fn fetch(session: &mut Session) -> Result<StorageReport, ErrorCode> {
    ask(session, FileRequest::FetchStorage).await?;
    let ServerMessage::Storage(report) = session
        .wait_for(|m| matches!(m, ServerMessage::Storage(_)))
        .await
    else {
        unreachable!()
    };
    Ok(report)
}

/// Message with these files (names and contents), and a text if given.
pub async fn post(
    session: &mut Session,
    server: SocketAddr,
    channel: ChannelId,
    text: Option<&str>,
    files: &[&[u8]],
) -> ChatMessage {
    let mut uploads = Vec::new();
    for (index, bytes) in files.iter().enumerate() {
        let name = format!("f{index}.bin");
        uploads.push(session.upload(server, channel, &name, bytes).await);
    }
    session.send(channel, text, &uploads).await.unwrap()
}

/// `pin_message`.
pub async fn pin(session: &mut Session, message_id: MessageId) {
    let (result, _) = session.ask(ClientMessage::PinMessage { message_id }).await;
    result.unwrap();
}

/// Messages received until `wanted`, which is last.
pub async fn until(
    session: &mut Session,
    wanted: impl Fn(&ServerMessage) -> bool,
) -> Vec<ServerMessage> {
    let mut received = Vec::new();
    loop {
        let message = session.next().await;
        let done = wanted(&message);
        received.push(message);
        if done {
            return received;
        }
    }
}

/// A `history_reset` of this channel among these messages?
pub fn has_reset(messages: &[ServerMessage], channel: ChannelId) -> bool {
    messages
        .iter()
        .any(|m| matches!(m, ServerMessage::HistoryReset { channel_id } if *channel_id == channel))
}

/// Latest page of a channel's history.
pub async fn history(session: &mut Session, channel_id: ChannelId) -> Vec<ChatMessage> {
    let anchor = disvoice_protocol::HistoryAnchor::Latest;
    let request = ClientMessage::FetchHistory { channel_id, anchor };
    session.ask(request).await.0.unwrap();
    let page = session
        .wait_for(|m| matches!(m, ServerMessage::History(_)))
        .await;
    let ServerMessage::History(History { messages, .. }) = page else {
        unreachable!()
    };
    messages
}

/// Messages of a channel, read in the storage report.
pub async fn messages_of(admin: &mut Session, channel: ChannelId) -> u64 {
    let report = fetch(admin).await.unwrap();
    let found = report.channels.iter().find(|c| c.channel_id == channel);
    found.map_or(0, |c| c.messages)
}

/// Waits, 5 s at most, until a channel has `count` messages.
pub async fn messages_until(admin: &mut Session, channel: ChannelId, count: u64) {
    for _ in 0..100 {
        if messages_of(admin, channel).await == count {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("channel {channel} never reached {count} messages");
}

/// Writes `count` messages of `author` into `place`, sent at the start of
/// the test clock, straight into the database, server stopped.
pub fn seed_messages(data: &Path, place: ChannelId, author: UserId, count: usize) {
    let mut connection = rusqlite::Connection::open(data.join("disvoice.sqlite")).unwrap();
    let transaction = connection.transaction().unwrap();
    for index in 0..count {
        transaction
            .execute(
                "INSERT INTO messages (channel_id, author_id, body, created_at)
                 VALUES (?1, ?2, ?3, ?4)",
                rusqlite::params![
                    i64::try_from(place.get()).unwrap(),
                    i64::try_from(author.get()).unwrap(),
                    format!("m{index}"),
                    START.0,
                ],
            )
            .unwrap();
    }
    transaction.commit().unwrap();
}
