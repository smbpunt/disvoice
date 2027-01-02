//! Storage settings of the admins against a real server (F267, F270): the
//! threshold of the alert, set by the protocol and by the configuration
//! file; a channel kept "forever" for its files and its messages is never
//! cleaned automatically.

mod common;
mod files_common;
mod raw_common;
mod storage_common;

use common::{Client, config_with_admin};
use disvoice_client_core::ConnectionError;
use disvoice_protocol::{
    AlertPercent, ClientMessage, ConfigText, DeletionPolicy, ErrorCode, FileRequest, QuotaSource,
    Retention, ServerMessage, StorageAlert, StorageLimits,
};
use files_common::Session;
use storage_common::{
    DAY, PASS, fetch, messages_of, messages_until, post, quotas, set_retention, start_server, until,
};
use tokio_tungstenite::tungstenite::Message;

const CHANNELS: &str = "\
[[channels]]\nname = \"général\"\ntype = \"text\"\nhistory = \"full\"\n\
[[channels]]\nname = \"court\"\ntype = \"text\"\nhistory = \"full\"\n";

const MIB: u64 = 1024 * 1024;

/// Threshold of the alert, if there is one.
fn threshold(alert: StorageAlert) -> Option<u64> {
    match alert {
        StorageAlert::NearLimit(near) => Some(near.threshold().get()),
        StorageAlert::None | StorageAlert::Unknown => None,
    }
}

/// Does the total quota alone raise the alert? The disk of the machine
/// may itself be near full: only the quota share is checked.
fn quota_alerts(alert: StorageAlert) -> bool {
    match alert {
        StorageAlert::NearLimit(near) => near
            .quota()
            .is_some_and(|share| share.get() >= near.threshold().get()),
        StorageAlert::None | StorageAlert::Unknown => false,
    }
}

/// Limits of 1 MiB of total quota with this threshold.
fn limits_at(percent: u64) -> StorageLimits {
    StorageLimits {
        alert_percent: AlertPercent::new(percent).unwrap(),
        ..quotas(Some(MIB), None)
    }
}

/// `set_storage_limits`, then the alert it spreads (before or after the
/// answer). One with another threshold was computed before: the disk of the
/// machine gives some at any time.
async fn alert_after(admin: &mut Session, limits: StorageLimits) -> StorageAlert {
    let request = ClientMessage::Files(FileRequest::SetStorageLimits(limits.into()));
    let (result, mut seen) = admin.ask(request).await;
    result.unwrap();
    let set = limits.alert_percent.get();
    let spread = |m: &ServerMessage| {
        matches!(m, ServerMessage::StorageAlert { alert }
            if threshold(*alert).is_none_or(|percent| percent == set))
    };
    if !seen.iter().any(spread) {
        seen.extend(until(admin, spread).await);
    }
    seen.into_iter()
        .rev()
        .find_map(|m| match m {
            ServerMessage::StorageAlert { alert } => Some(alert),
            _ => None,
        })
        .unwrap()
}

/// F267: with half of the total quota used, a threshold of 51 % gives no
/// alert and 50 % gives it, to the connected admins, carrying the
/// threshold; the `welcome` of an admin carries it, a member gets none;
/// `storage` tells the threshold.
#[tokio::test]
async fn the_threshold_is_set_by_the_admins() {
    let data = tempfile::tempdir().unwrap();
    let admin_client = Client::new();
    let config = config_with_admin(&admin_client, CHANNELS);
    let (server, _clock) = start_server(config, data.path()).await;
    let address = server.local_addr();
    let mut admin = Session::open(address, &admin_client, "admin").await;
    let general = admin.channel("général");
    storage_common::set_limits(&mut admin, limits_at(80))
        .await
        .unwrap();
    // Exactly half of 1 MiB.
    post(&mut admin, address, general, None, &[&vec![1; 512 * 1024]]).await;
    let mut admin = Session::open(address, &admin_client, "admin").await;
    assert!(!quota_alerts(admin.server.storage_alert));
    let alert = alert_after(&mut admin, limits_at(50)).await;
    assert_eq!(threshold(alert), Some(50));
    assert!(quota_alerts(alert));
    let report = fetch(&mut admin).await.unwrap();
    assert_eq!(report.limits.alert_percent.get(), 50);
    assert_eq!(report.total_quota_source, QuotaSource::Settings);
    let member = Session::open(address, &Client::new(), "alice").await;
    assert_eq!(member.server.storage_alert, StorageAlert::None);
    let mut admin = Session::open(address, &admin_client, "admin").await;
    assert_eq!(threshold(admin.server.storage_alert), Some(50));
    // Just above the share used: the quota no longer alerts.
    let alert = alert_after(&mut admin, limits_at(51)).await;
    assert!(!quota_alerts(alert), "{alert:?}");
    assert!(threshold(alert).is_none_or(|percent| percent == 51));
    server.shutdown().await;
}

/// F267: against the server, a threshold of 0 or 101 % is refused
/// (`malformed_message`), 1 and 100 % are accepted and kept.
#[tokio::test]
async fn threshold_bounds_on_the_server() {
    let data = tempfile::tempdir().unwrap();
    let admin_client = Client::new();
    // Without a threshold: 80 %.
    let extra = format!("{CHANNELS}[storage]\nmax_file_mb = 10\n");
    let config = config_with_admin(&admin_client, &extra);
    let (server, _clock) = start_server(config, data.path()).await;
    let address = server.local_addr();
    let mut admin = Session::open(address, &admin_client, "admin").await;
    for (request, percent) in [(900, 0), (901, 101)] {
        let frame = format!(
            r#"{{"request_id":{request},"type":"set_storage_limits","max_file_bytes":10485760,"total_quota_bytes":null,"member_quota_bytes":null,"alert_percent":{percent}}}"#
        );
        admin.raw.send_raw(Message::text(frame)).await;
        let refused = admin
            .wait_for(|m| matches!(m, ServerMessage::Error { .. }))
            .await;
        let ServerMessage::Error { error, .. } = refused else {
            unreachable!()
        };
        assert_eq!(error, ErrorCode::MalformedMessage, "{percent}");
    }
    assert_eq!(
        fetch(&mut admin).await.unwrap().limits.alert_percent.get(),
        80
    );
    for percent in [1, 100] {
        storage_common::set_limits(&mut admin, limits_at(percent))
            .await
            .unwrap();
        let kept = fetch(&mut admin).await.unwrap().limits.alert_percent;
        assert_eq!(kept.get(), percent);
    }
    server.shutdown().await;
}

/// The configuration text with `from` replaced by `to`.
fn replaced(text: &str, from: &str, to: &str) -> ConfigText {
    assert!(text.contains(from), "{text}");
    ConfigText::new(text.replace(from, to)).unwrap()
}

/// F267: the threshold is read from `[storage]` of the file, written back,
/// and changed by `apply_config` (the MCP); 0 and 101 % are refused, 1 and
/// 100 % accepted.
#[tokio::test]
async fn the_threshold_is_in_the_configuration() {
    let data = tempfile::tempdir().unwrap();
    let admin_client = Client::new();
    let extra = format!("{CHANNELS}[storage]\nalert_percent = 90\n");
    let config = config_with_admin(&admin_client, &extra);
    let (server, _clock) = start_server(config, data.path()).await;
    let address = server.local_addr();
    let mut chief = admin_client.connect(address, "chef", None).await.unwrap();
    let current = chief.get_config().await.unwrap();
    let text = current.toml.as_str().to_owned();
    assert!(text.contains("alert_percent = 90"), "{text}");
    let seventy = replaced(&text, "alert_percent = 90", "alert_percent = 70");
    let plan = chief
        .plan_config(seventy.clone(), current.revision)
        .await
        .unwrap();
    let summary = "modifie le stockage : seuil d'alerte 90 % → 70 %";
    assert!(
        plan.changes.iter().any(|c| c.summary.as_str() == summary),
        "{:?}",
        plan.changes
    );
    for percent in [0, 101] {
        let refused = replaced(
            &text,
            "alert_percent = 90",
            &format!("alert_percent = {percent}"),
        );
        let result = chief
            .apply_config(refused, current.revision, DeletionPolicy::Refuse)
            .await;
        assert!(
            matches!(
                result,
                Err(ConnectionError::Rejected(ErrorCode::InvalidConfig { .. }))
            ),
            "{percent}: {result:?}"
        );
    }
    let mut revision = current.revision;
    let mut text = text;
    for (from, to) in [(90, 1), (1, 100), (100, 70)] {
        let next = replaced(
            &text,
            &format!("alert_percent = {from}"),
            &format!("alert_percent = {to}"),
        );
        revision = chief
            .apply_config(next, revision, DeletionPolicy::Refuse)
            .await
            .unwrap()
            .revision;
        text = chief.get_config().await.unwrap().toml.as_str().to_owned();
        assert!(text.contains(&format!("alert_percent = {to}")), "{text}");
    }
    drop(chief);
    let mut admin = Session::open(address, &admin_client, "admin").await;
    let report = fetch(&mut admin).await.unwrap();
    assert_eq!(report.limits.alert_percent.get(), 70);
    server.shutdown().await;
}

/// F270: a channel whose files and messages are kept "forever" (the
/// default, set again here by the protocol) keeps everything after more
/// than a year of retention passes, while a channel kept 365 days is
/// emptied; the configuration shows « forever » for both settings.
#[tokio::test]
async fn forever_means_no_automatic_cleanup() {
    let data = tempfile::tempdir().unwrap();
    let admin_client = Client::new();
    let config = config_with_admin(&admin_client, CHANNELS);
    let (server, clock) = start_server(config, data.path()).await;
    let address = server.local_addr();
    let mut admin = Session::open(address, &admin_client, "admin").await;
    let (general, short) = (admin.channel("général"), admin.channel("court"));
    for channel in [general, short] {
        post(&mut admin, address, channel, Some("vieux"), &[b"abc"]).await;
    }
    let forever = (Retention::Forever, Retention::Forever);
    set_retention(&mut admin, general, forever).await.unwrap();
    let year = (Retention::Days365, Retention::Days365);
    set_retention(&mut admin, short, year).await.unwrap();
    clock.advance_seconds(400 * DAY);
    messages_until(&mut admin, short, 0).await;
    tokio::time::sleep(PASS * 4).await;
    assert_eq!(messages_of(&mut admin, general).await, 1);
    let report = fetch(&mut admin).await.unwrap();
    let kept = report.channels.iter().find(|c| c.channel_id == general);
    assert_eq!(kept.map(|c| (c.files, c.bytes)), Some((1, 3)));
    drop(admin);
    let mut chief = admin_client.connect(address, "chef", None).await.unwrap();
    let text = chief.get_config().await.unwrap().toml.as_str().to_owned();
    let block = text
        .split("[[channels]]")
        .find(|block| block.contains("name = \"général\""))
        .unwrap();
    assert!(block.contains("keep_files = \"forever\""), "{block}");
    assert!(block.contains("keep_messages = \"forever\""), "{block}");
    server.shutdown().await;
}
