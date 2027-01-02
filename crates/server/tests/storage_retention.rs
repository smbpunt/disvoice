//! Retention and alert against a real server with a test clock (F258,
//! F260): the hourly pass, pinned messages spared, `history_reset` only to
//! those who read the channel, the alert at 80 % of the total quota; the
//! retention and `[storage]` in the configuration file.

mod common;
mod config_common;
mod files_common;
mod raw_common;
mod storage_common;

use std::time::Duration;

use common::settings::{agreeing, set_in};
use common::{Client, config_with_admin};
use config_common::backups;
use disvoice_protocol::{
    ChangeAction, CleanupAction, ConfigText, DeletionPolicy, ErrorCode, Percent, Retention,
    ServerMessage, SettingValue, StorageAlert,
};
use files_common::Session;
use storage_common::{
    DAY, HOUR, PASS, apply, apply_seen, fetch, has_reset, messages_of, messages_until, pin, post,
    quotas, seed_messages, set_limits, set_retention, start_server, until,
};

const CHANNELS: &str = "\
[[channels]]\nname = \"général\"\ntype = \"text\"\nhistory = \"full\"\n\
[[channels]]\nname = \"réservé\"\ntype = \"text\"\nview = []\n";

const WEEK: (Retention, Retention) = (Retention::Days7, Retention::Days7);

/// Waits a few passes of the retention.
async fn some_passes() {
    tokio::time::sleep(PASS * 4).await;
}

/// F258: kept 7 days, a message stays at 6 d 23 h and leaves at 7 d 1 h,
/// at the next pass; a pinned message stays.
#[tokio::test]
async fn retention_of_seven_days() {
    let data = tempfile::tempdir().unwrap();
    let admin_client = Client::new();
    let config = config_with_admin(&admin_client, CHANNELS);
    let (server, clock) = start_server(config, data.path()).await;
    let address = server.local_addr();
    let mut admin = Session::open(address, &admin_client, "admin").await;
    let general = admin.channel("général");
    let old = post(&mut admin, address, general, Some("vieux"), &[b"x"]).await;
    let pinned = post(&mut admin, address, general, Some("épinglé"), &[b"yy"]).await;
    pin(&mut admin, pinned.id).await;
    set_retention(&mut admin, general, WEEK).await.unwrap();
    clock.advance_seconds(7 * DAY - HOUR);
    some_passes().await;
    assert_eq!(messages_of(&mut admin, general).await, 2);
    clock.advance_seconds(2 * HOUR);
    let deleted = tokio::time::timeout(
        Duration::from_secs(5),
        admin.wait_for(|m| matches!(m, ServerMessage::MessageDeleted { .. })),
    )
    .await
    .expect("removed at the next pass");
    assert!(
        matches!(deleted, ServerMessage::MessageDeleted { message_id, .. } if message_id == old.id)
    );
    let report = fetch(&mut admin).await.unwrap();
    assert_eq!(
        report.files_bytes, 2,
        "the file of the pinned message stays"
    );
    assert_eq!(messages_of(&mut admin, general).await, 1);
    server.shutdown().await;
}

/// F258, F247: a pass that removes several messages sends `history_reset`
/// to those who read the channel, not to a member for a reserved channel;
/// a retention set on a channel applies at once.
#[tokio::test]
async fn history_reset_only_to_readers() {
    let data = tempfile::tempdir().unwrap();
    let admin_client = Client::new();
    let config = config_with_admin(&admin_client, CHANNELS);
    let (server, clock) = start_server(config, data.path()).await;
    let address = server.local_addr();
    let mut admin = Session::open(address, &admin_client, "admin").await;
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let general = admin.channel("général");
    let reserved = admin.channel("réservé");
    for channel in [general, reserved] {
        for text in ["un", "deux"] {
            post(&mut admin, address, channel, Some(text), &[]).await;
        }
    }
    clock.advance_seconds(8 * DAY);
    // Applied at once: the resets may come before the acknowledgement.
    let mut seen = Vec::new();
    for channel_id in [general, reserved] {
        let keep_messages = Retention::Days7;
        let request = set_in(channel_id, SettingValue::KeepMessages { keep_messages });
        let asked = admin.ask(request.clone()).await.0;
        let Err(ErrorCode::ConfirmationRequired { impact }) = asked else {
            panic!("shorter, it is agreed to first: {asked:?}");
        };
        let (result, before) = admin.ask(agreeing(request, impact.id)).await;
        result.unwrap();
        seen.extend(before);
    }
    while !(has_reset(&seen, general) && has_reset(&seen, reserved)) {
        seen.push(admin.next().await);
    }
    post(&mut admin, address, general, Some("fin"), &[]).await;
    let received = until(&mut alice, |m| {
        matches!(m, ServerMessage::MessageCreated { message }
            if message.content.as_text().unwrap().body().is_some_and(|b| b.as_str() == "fin"))
    })
    .await;
    assert!(has_reset(&received, general));
    assert!(!has_reset(&received, reserved));
    server.shutdown().await;
}

/// Share of the total quota in an alert.
fn quota_share(alert: StorageAlert) -> Option<u64> {
    match alert {
        StorageAlert::NearLimit(near) => near.quota().map(|p| p.get()),
        StorageAlert::None | StorageAlert::Unknown => None,
    }
}

/// Is this alert about the disk of the machine alone? One may come at any time.
fn of_the_disk(alert: StorageAlert) -> bool {
    let StorageAlert::NearLimit(near) = alert else {
        return false;
    };
    let reached =
        |share: Option<Percent>| share.is_some_and(|share| share.get() >= near.threshold().get());
    reached(near.disk()) && !reached(near.quota())
}

/// Alerts received until one satisfies `wanted`, which is last, without those
/// of the disk.
async fn alerts_until(
    admin: &mut Session,
    wanted: impl Fn(Option<u64>) -> bool,
) -> Vec<Option<u64>> {
    let received = until(
        admin,
        |m| matches!(m, ServerMessage::StorageAlert { alert } if wanted(quota_share(*alert))),
    )
    .await;
    received
        .iter()
        .filter_map(|m| match m {
            ServerMessage::StorageAlert { alert } if !of_the_disk(*alert) => {
                Some(quota_share(*alert))
            }
            _ => None,
        })
        .collect()
}

/// F260: 79 % of the total quota gives no alert, 80 % gives it, to admins
/// only, also in the `welcome`; it is lifted once the files are removed.
/// The disk of the machine may itself be near full: only the quota share
/// is checked.
#[tokio::test]
async fn alert_at_eighty_percent() {
    let data = tempfile::tempdir().unwrap();
    let admin_client = Client::new();
    let config = config_with_admin(&admin_client, CHANNELS);
    let (server, _clock) = start_server(config, data.path()).await;
    let address = server.local_addr();
    let mut admin = Session::open(address, &admin_client, "admin").await;
    let general = admin.channel("général");
    set_limits(&mut admin, quotas(Some(1024 * 1024), None))
        .await
        .unwrap();
    // 838 860 bytes: 79.99 % of 1 MiB.
    let big = vec![7; 838_860];
    let first = post(&mut admin, address, general, Some("gros"), &[&big]).await;
    // A new session of the admin replaces the first and reads the alert.
    let mut admin = Session::open(address, &admin_client, "admin").await;
    assert!(quota_share(admin.server.storage_alert).is_none_or(|p| p < 80));
    // The alert follows the end of the transfer.
    let upload = admin.upload(address, general, "octet.bin", b"z").await;
    let alerts = alerts_until(&mut admin, |share| share == Some(80)).await;
    assert_eq!(alerts, [Some(80)], "one alert, at the 80th percent");
    let second = admin
        .send(general, Some("un octet"), &[upload])
        .await
        .unwrap();
    let member = Session::open(address, &Client::new(), "alice").await;
    assert_eq!(member.server.storage_alert, StorageAlert::None);
    let mut admin = Session::open(address, &admin_client, "admin").await;
    assert_eq!(quota_share(admin.server.storage_alert), Some(80));
    // The connected admin sees it lifted: the alert comes before the answer.
    let file_id = first.content.attachments()[0].id;
    let seen = apply_seen(&mut admin, CleanupAction::File { file_id }).await;
    let lifted = seen.iter().any(|m| {
        matches!(m, ServerMessage::StorageAlert { alert } if quota_share(*alert).is_none_or(|p| p == 0))
    });
    assert!(lifted, "{seen:?}");
    let file_id = second.content.attachments()[0].id;
    apply(&mut admin, CleanupAction::File { file_id })
        .await
        .unwrap();
    server.shutdown().await;
}

/// Configuration with two admins: two sessions that do not replace each
/// other.
fn two_admins(first: &Client, second: &Client) -> disvoice_server::Config {
    let admins = format!(
        "admins = [\"{}\", \"{}\"]\n{CHANNELS}",
        first.identity.public_key().to_hex(),
        second.identity.public_key().to_hex()
    );
    common::config(&admins)
}

/// The configuration with #général kept 7 days and new storage limits.
fn shortened(text: &str) -> ConfigText {
    let shortened = text
        .replacen("keep_messages = \"forever\"", "keep_messages = 7", 1)
        .replace("max_file_mb = 10", "max_file_mb = 20\ntotal_quota_mb = 512");
    ConfigText::new(shortened).unwrap()
}

/// The applied configuration is in force and written back.
async fn assert_written(admin: &mut Session, chief: &mut disvoice_client_core::Connection) {
    let limits = fetch(admin).await.unwrap().limits;
    assert_eq!(limits.max_file_bytes.get(), 20 * 1024 * 1024);
    let total = limits.total_quota_bytes.map(|q| q.get());
    assert_eq!(total, Some(512 * 1024 * 1024));
    let written = chief.get_config().await.unwrap();
    assert!(written.toml.as_str().contains("keep_messages = 7"));
    assert!(written.toml.as_str().contains("total_quota_mb = 512"));
}

/// F258, F259, F84: retention and `[storage]` are read from and written to
/// the configuration; a shortened retention that removes messages is a
/// deletion, refused with `deletions: "refuse"`, saved before being applied.
#[tokio::test]
async fn shortened_retention_in_the_configuration() {
    let data = tempfile::tempdir().unwrap();
    let (admin_client, chief_client) = (Client::new(), Client::new());
    let (server, clock) = start_server(two_admins(&admin_client, &chief_client), data.path()).await;
    let address = server.local_addr();
    let mut admin = Session::open(address, &admin_client, "admin").await;
    let general = admin.channel("général");
    for text in ["un", "deux", "trois"] {
        post(&mut admin, address, general, Some(text), &[]).await;
    }
    clock.advance_seconds(30 * DAY);
    let mut chief = chief_client.connect(address, "chef", None).await.unwrap();
    let current = chief.get_config().await.unwrap();
    let text = current.toml.as_str();
    assert!(text.contains("keep_messages = \"forever\""), "{text}");
    assert!(text.contains("[storage]\n# "), "{text}");
    assert!(text.contains("max_file_mb = 10"), "{text}");
    let shortened = shortened(text);
    let plan = chief
        .plan_config(shortened.clone(), current.revision)
        .await
        .unwrap();
    let cut = "modifie tous les canaux : messages gardés 7 jours : supprime 3 messages";
    let found = plan.changes.iter().find(|c| c.summary.as_str() == cut);
    assert_eq!(
        found.map(|c| c.action),
        Some(ChangeAction::Delete),
        "{:?}",
        plan.changes
    );
    let refused = chief
        .apply_config(shortened.clone(), current.revision, DeletionPolicy::Refuse)
        .await;
    assert!(matches!(
        refused,
        Err(disvoice_client_core::ConnectionError::Rejected(
            ErrorCode::DeletionsNotAllowed
        ))
    ));
    assert_eq!(messages_of(&mut admin, general).await, 3);
    chief
        .apply_config(shortened, current.revision, DeletionPolicy::Allow)
        .await
        .unwrap();
    assert_eq!(backups(data.path()), 1);
    // The retention task runs the pass the application asked for.
    messages_until(&mut admin, general, 0).await;
    assert_written(&mut admin, &mut chief).await;
    server.shutdown().await;
}

/// F258, T117: a retention over several pages of 100; at the end, the
/// member connected gets their unread counts again by `view_refreshed`,
/// with only the message that stays.
#[tokio::test]
async fn a_long_retention_sends_the_unread_counts_again_at_the_end() {
    let data = tempfile::tempdir().unwrap();
    let config = |admin: &Client| config_with_admin(admin, CHANNELS);
    let (admin, alice_client) = (Client::new(), Client::new());
    let (server, _clock) = start_server(config(&admin), data.path()).await;
    let address = server.local_addr();
    let mut root = Session::open(address, &admin, "root").await;
    let general = root.channel("général");
    post(&mut root, address, general, Some("premier"), &[]).await;
    let author = root.user_id;
    server.shutdown().await;
    seed_messages(data.path(), general, author, 249);
    let (server, clock) = start_server(config(&admin), data.path()).await;
    let address = server.local_addr();
    let mut root = Session::open(address, &admin, "root").await;
    let mut alice = Session::open(address, &alice_client, "alice").await;
    clock.advance_seconds(10 * DAY);
    post(&mut root, address, general, Some("récent"), &[]).await;
    set_retention(&mut root, general, WEEK).await.unwrap();
    let unread_of_general = |m: &ServerMessage| match m {
        ServerMessage::ViewRefreshed { server } => server
            .unread
            .iter()
            .find(|unread| unread.channel_id == general)
            .map(|unread| unread.count),
        _ => None,
    };
    let refreshed = until(&mut alice, |m| unread_of_general(m) == Some(1));
    let seen = tokio::time::timeout(Duration::from_secs(5), refreshed)
        .await
        .expect("unread counts sent again with the message that stays");
    assert!(has_reset(&seen, general));
    assert_eq!(messages_of(&mut root, general).await, 1);
    server.shutdown().await;
}
