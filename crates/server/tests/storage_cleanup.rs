//! Cleanups against a real server (F247, F255 to F257): for each target,
//! the plan announces what leaves; one message touched gives
//! `message_edited` or `message_deleted`, several a `history_reset` to
//! those who read the channel; the database is saved before a channel is
//! emptied; a member is refused everywhere.

mod common;
mod config_common;
mod files_common;
mod raw_common;
mod storage_common;

use common::{Client, config_with_admin};
use config_common::backups;
use disvoice_protocol::{
    ApplyCleanup, ChannelId, CleanupAction, CleanupCount, CleanupTarget, Days, DeletionPolicy,
    ErrorCode, FileRequest, Retention, ServerMessage,
};
use files_common::{Session, stored_files};
use storage_common::{
    DAY, apply, ask, fetch, has_reset, history, pin, plan, post, quotas, set_limits, set_retention,
    start_server, until,
};

const CHANNELS: &str = "\
[[channels]]\nname = \"général\"\ntype = \"text\"\nhistory = \"full\"\n\
[[channels]]\nname = \"archives\"\ntype = \"text\"\nhistory = \"full\"\n\
[[channels]]\nname = \"réservé\"\ntype = \"text\"\nview = []\n";

fn count(messages: u64, files: u64, bytes: u64) -> CleanupCount {
    CleanupCount {
        messages,
        files,
        bytes,
    }
}

/// Messages received by `session` until its own message `text` arrives.
async fn until_text(session: &mut Session, text: &str) -> Vec<ServerMessage> {
    until(session, |m| {
        matches!(m, ServerMessage::MessageCreated { message }
            if message.content.as_text().unwrap().body().is_some_and(|b| b.as_str() == text))
    })
    .await
}

/// F256, F247: the files of a channel leave, their messages stay, except a
/// message without text; the reader gets one `history_reset`.
#[tokio::test]
async fn files_of_a_channel_leave_and_their_messages_stay() {
    let data = tempfile::tempdir().unwrap();
    let admin_client = Client::new();
    let (server, _clock) =
        start_server(config_with_admin(&admin_client, CHANNELS), data.path()).await;
    let address = server.local_addr();
    let mut admin = Session::open(address, &admin_client, "admin").await;
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let general = alice.channel("général");
    let archives = alice.channel("archives");
    let photos: [&[u8]; 2] = [b"un", b"deux"];
    post(&mut alice, address, general, Some("photos"), &photos).await;
    post(&mut alice, address, general, None, &[b"trois"]).await;
    post(&mut alice, address, archives, None, &[b"ailleurs"]).await;
    let target = CleanupTarget::ChannelFiles {
        channel_id: general,
    };
    let planned = plan(&mut admin, target).await.unwrap();
    assert_eq!(planned, count(1, 3, 11));
    let action = CleanupAction::ChannelFiles {
        channel_id: general,
    };
    assert_eq!(apply(&mut admin, action).await.unwrap(), planned);
    let received = until(&mut alice, |m| {
        matches!(m, ServerMessage::HistoryReset { .. })
    })
    .await;
    assert!(has_reset(&received, general));
    // Nothing left to remove: the plan says so.
    assert_eq!(plan(&mut admin, target).await.unwrap(), count(0, 0, 0));
    assert_eq!(
        stored_files(data.path()),
        1,
        "contents erased from the disk"
    );
    let history = history(&mut admin, general).await;
    let texts: Vec<usize> = history
        .iter()
        .map(|m| m.content.attachments().len())
        .collect();
    assert_eq!(texts, [0], "the message with text stays, without its files");
    server.shutdown().await;
}

/// F256, F247: one file alone gives `message_edited`, without `edited_at`,
/// then `message_deleted` when a message without text loses its last file.
#[tokio::test]
async fn a_single_file_edits_then_deletes_its_message() {
    let data = tempfile::tempdir().unwrap();
    let admin_client = Client::new();
    let (server, _clock) =
        start_server(config_with_admin(&admin_client, CHANNELS), data.path()).await;
    let address = server.local_addr();
    let mut admin = Session::open(address, &admin_client, "admin").await;
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let archives = alice.channel("archives");
    let single = post(&mut alice, address, archives, None, &[b"quatre", b"cinq"]).await;
    let file_id = single.content.attachments()[0].id;
    let target = CleanupTarget::File { file_id };
    assert_eq!(plan(&mut admin, target).await.unwrap(), count(0, 1, 6));
    let applied = apply(&mut admin, CleanupAction::File { file_id }).await;
    assert_eq!(applied.unwrap(), count(0, 1, 6));
    let edited = alice
        .wait_for(|m| matches!(m, ServerMessage::MessageEdited { .. }))
        .await;
    let ServerMessage::MessageEdited { message } = edited else {
        unreachable!()
    };
    assert_eq!(message.id, single.id);
    assert_eq!(message.edited_at, None, "a cleanup is not an edit");
    let file_id = single.content.attachments()[1].id;
    let applied = apply(&mut admin, CleanupAction::File { file_id }).await;
    assert_eq!(applied.unwrap(), count(1, 1, 4));
    let deleted = alice
        .wait_for(|m| matches!(m, ServerMessage::MessageDeleted { .. }))
        .await;
    let gone = matches!(deleted, ServerMessage::MessageDeleted { message_id, .. } if message_id == single.id);
    assert!(gone);
    assert_eq!(stored_files(data.path()), 0);
    let unknown = apply(&mut admin, CleanupAction::File { file_id }).await;
    assert_eq!(unknown, Err(ErrorCode::NotFound));
    server.shutdown().await;
}

/// F256: files older than N days on the whole server, the age being that of
/// their message (test clock).
#[tokio::test]
async fn files_older_than_n_days() {
    let data = tempfile::tempdir().unwrap();
    let admin_client = Client::new();
    let (server, clock) =
        start_server(config_with_admin(&admin_client, CHANNELS), data.path()).await;
    let address = server.local_addr();
    let mut admin = Session::open(address, &admin_client, "admin").await;
    let general = admin.channel("général");
    let archives = admin.channel("archives");
    post(&mut admin, address, general, Some("vieux"), &[b"aaaa"]).await;
    clock.advance_seconds(DAY);
    post(&mut admin, address, archives, Some("récent"), &[b"bb"]).await;
    clock.advance_seconds(7 * DAY);
    let days = Days::new(7).unwrap();
    let target = CleanupTarget::FilesOlderThan { days };
    assert_eq!(plan(&mut admin, target).await.unwrap(), count(0, 1, 4));
    let applied = apply(&mut admin, CleanupAction::FilesOlderThan { days }).await;
    assert_eq!(applied.unwrap(), count(0, 1, 4));
    assert_eq!(stored_files(data.path()), 1);
    server.shutdown().await;
}

/// F256, F257: emptying a channel removes all its messages, pinned
/// included, after a backup; the readers reload it, a member does not see
/// the reset of a reserved channel; unread counts are sent again.
#[tokio::test]
async fn emptying_a_channel_saves_the_database_first() {
    let data = tempfile::tempdir().unwrap();
    let admin_client = Client::new();
    let (server, _clock) =
        start_server(config_with_admin(&admin_client, CHANNELS), data.path()).await;
    let address = server.local_addr();
    let mut admin = Session::open(address, &admin_client, "admin").await;
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let general = admin.channel("général");
    let reserved = admin.channel("réservé");
    for text in ["un", "deux"] {
        post(&mut admin, address, reserved, Some(text), &[]).await;
    }
    let pinned = post(&mut admin, address, general, Some("épinglé"), &[b"x"]).await;
    pin(&mut admin, pinned.id).await;
    post(&mut admin, address, general, Some("autre"), &[]).await;
    let target = CleanupTarget::ChannelMessages {
        channel_id: general,
    };
    assert_eq!(plan(&mut admin, target).await.unwrap(), count(2, 1, 1));
    assert_eq!(backups(data.path()), 0, "a plan saves nothing");
    let action = CleanupAction::ChannelMessages {
        channel_id: reserved,
    };
    assert_eq!(apply(&mut admin, action).await.unwrap(), count(2, 0, 0));
    let action = CleanupAction::ChannelMessages {
        channel_id: general,
    };
    assert_eq!(apply(&mut admin, action).await.unwrap(), count(2, 1, 1));
    assert_eq!(backups(data.path()), 2);
    post(&mut admin, address, general, Some("fin"), &[]).await;
    let received = until_text(&mut alice, "fin").await;
    assert!(has_reset(&received, general));
    assert!(!has_reset(&received, reserved), "reserved channel unseen");
    let refreshed = received
        .iter()
        .find_map(|m| match m {
            ServerMessage::ViewRefreshed { server } => Some(server.unread.clone()),
            _ => None,
        })
        .expect("unread counts sent again");
    assert!(refreshed.iter().all(|unread| unread.channel_id != general));
    assert_eq!(stored_files(data.path()), 0);
    server.shutdown().await;
}

/// F256: `deletions: "refuse"` is refused; a member is refused every
/// storage request; an unknown channel is not found.
#[tokio::test]
async fn refusals() {
    let data = tempfile::tempdir().unwrap();
    let admin_client = Client::new();
    let (server, _clock) =
        start_server(config_with_admin(&admin_client, CHANNELS), data.path()).await;
    let address = server.local_addr();
    let mut admin = Session::open(address, &admin_client, "admin").await;
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let general = admin.channel("général");
    let action = CleanupAction::ChannelFiles {
        channel_id: general,
    };
    let refused = ApplyCleanup {
        target: action,
        deletions: DeletionPolicy::Refuse,
    };
    let request = FileRequest::ApplyCleanup(refused);
    assert_eq!(
        ask(&mut admin, request.clone()).await,
        Err(ErrorCode::DeletionsNotAllowed)
    );
    let target = CleanupTarget::from(action);
    let kept = (Retention::Days7, Retention::Days7);
    let forbidden = Err(ErrorCode::Forbidden);
    assert_eq!(ask(&mut alice, request).await, forbidden);
    assert_eq!(apply(&mut alice, action).await.map(|_| ()), forbidden);
    assert_eq!(plan(&mut alice, target).await.map(|_| ()), forbidden);
    assert_eq!(fetch(&mut alice).await.map(|_| ()), forbidden);
    assert_eq!(set_limits(&mut alice, quotas(None, None)).await, forbidden);
    assert_eq!(set_retention(&mut alice, general, kept).await, forbidden);
    let unknown = ChannelId::new(999).unwrap();
    let missing = CleanupTarget::ChannelMessages {
        channel_id: unknown,
    };
    assert_eq!(plan(&mut admin, missing).await, Err(ErrorCode::NotFound));
    let missing = set_retention(&mut admin, unknown, kept).await;
    assert_eq!(missing, Err(ErrorCode::NotFound));
    server.shutdown().await;
}

/// F255: the view of the storage: files, heaviest channels, largest files.
#[tokio::test]
async fn the_storage_report() {
    let data = tempfile::tempdir().unwrap();
    let admin_client = Client::new();
    // Without a threshold: the limits of a new server.
    let extra = format!("{CHANNELS}[storage]\nmax_file_mb = 10\n");
    let config = config_with_admin(&admin_client, &extra);
    let (server, _clock) = start_server(config, data.path()).await;
    let address = server.local_addr();
    let mut admin = Session::open(address, &admin_client, "admin").await;
    let general = admin.channel("général");
    let archives = admin.channel("archives");
    post(
        &mut admin,
        address,
        general,
        Some("a"),
        &[b"0123456789", b"01"],
    )
    .await;
    post(&mut admin, address, archives, None, &[b"0123"]).await;
    let report = fetch(&mut admin).await.unwrap();
    assert_eq!(report.files_bytes, 16);
    assert_eq!(report.gif_library_bytes, 0);
    assert!(report.database_bytes > 0);
    assert!(report.disk_free_bytes <= report.disk_total_bytes);
    assert_eq!(report.limits, quotas(None, None));
    let heaviest: Vec<(ChannelId, u64, u64, u64)> = report
        .channels
        .iter()
        .map(|c| (c.channel_id, c.messages, c.files, c.bytes))
        .collect();
    assert_eq!(heaviest[0], (general, 1, 2, 12));
    assert_eq!(heaviest[1], (archives, 1, 1, 4));
    assert_eq!(heaviest.len(), 3);
    let sizes: Vec<u64> = report.largest.iter().map(|f| f.size.get()).collect();
    assert_eq!(sizes, [10, 4, 2]);
    assert_eq!(report.largest[0].author_nickname.as_str(), "admin");
    server.shutdown().await;
}
