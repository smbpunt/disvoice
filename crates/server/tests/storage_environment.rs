//! Total quota set by the environment of the server against a real server
//! (F271): it wins over the file and the database, the protocol and the
//! configuration (`apply_config`, the mirror file) cannot change it, the
//! other limits still change; an invalid value stops the server.

mod common;
mod files_common;
mod mirror_common;
mod raw_common;
mod storage_common;
mod support;

use std::path::Path;
use std::sync::Arc;

use common::Client;
use common::start;
use disvoice_client_core::ConnectionError;
use disvoice_protocol::{
    ConfigText, DeletionPolicy, ErrorCode, QuotaBytes, QuotaScope, QuotaSource,
};
use disvoice_server::{Config, ManualClock, RunningServer, ServerOptions};
use files_common::{Session, file};
use mirror_common::{POLL, Paths, SETTLE, log_until, logs, mirror_file};
use storage_common::{PASS, START, fetch, quotas, set_limits};

const MIB: u64 = 1024 * 1024;

/// 2 MiB, set by the environment.
fn imposed() -> QuotaBytes {
    QuotaBytes::new(2 * MIB).unwrap()
}

/// Server with this configuration and the total quota of the environment.
async fn start_imposed(config: Config, data: &Path) -> RunningServer {
    start_with(config, data, Some(imposed())).await
}

/// Server with this configuration and this total quota of the
/// environment, if any.
async fn start_with(config: Config, data: &Path, total: Option<QuotaBytes>) -> RunningServer {
    let options = ServerOptions {
        clock: Arc::new(ManualClock::new(START)),
        retention_interval: PASS,
        total_quota: total,
        ..ServerOptions::new(config, data.to_path_buf())
    };
    start(options).await.expect("server start")
}

/// Total quota and its source, read by an admin.
async fn total_of(server: &RunningServer, admin: &Client) -> (Option<u64>, QuotaSource) {
    let mut session = Session::open(server.local_addr(), admin, "admin").await;
    let report = fetch(&mut session).await.unwrap();
    let total = report.limits.total_quota_bytes.map(|q| q.get());
    (total, report.total_quota_source)
}

/// F271: a quota set by an admin (3 MiB) is replaced at the restart with
/// the variable (2 MiB), told as coming from the environment; restarted
/// without the variable, the quota keeps 2 MiB and the protocol sets it
/// again.
#[tokio::test]
async fn the_variable_wins_then_leaves_its_value() {
    let data = tempfile::tempdir().unwrap();
    let (admin_client, chief_client) = (Client::new(), Client::new());
    let config = two_admins(&admin_client, &chief_client);
    let server = start_with(config.clone(), data.path(), None).await;
    let mut admin = Session::open(server.local_addr(), &admin_client, "admin").await;
    set_limits(&mut admin, quotas(Some(3 * MIB), None))
        .await
        .unwrap();
    drop(admin);
    let before = total_of(&server, &admin_client).await;
    assert_eq!(before, (Some(3 * MIB), QuotaSource::Settings));
    server.shutdown().await;
    let server = start_imposed(config.clone(), data.path()).await;
    let imposed = total_of(&server, &admin_client).await;
    assert_eq!(imposed, (Some(2 * MIB), QuotaSource::Environment));
    server.shutdown().await;
    let server = start_with(config, data.path(), None).await;
    let kept = total_of(&server, &admin_client).await;
    assert_eq!(kept, (Some(2 * MIB), QuotaSource::Settings));
    let mut admin = Session::open(server.local_addr(), &admin_client, "admin").await;
    let free = quotas(Some(4 * MIB), None);
    assert_eq!(set_limits(&mut admin, free).await, Ok(()));
    let total = fetch(&mut admin).await.unwrap().limits.total_quota_bytes;
    assert_eq!(total.map(|q| q.get()), Some(4 * MIB));
    server.shutdown().await;
}

/// Configuration with two admins and a total quota of 5 MiB in the file.
fn two_admins(first: &Client, second: &Client) -> Config {
    let extra = format!(
        "admins = [\"{}\", \"{}\"]\n[[channels]]\nname = \"général\"\ntype = \"text\"\n\
         [storage]\ntotal_quota_mb = 5\n",
        first.identity.public_key().to_hex(),
        second.identity.public_key().to_hex()
    );
    common::config(&extra)
}

/// F271: the quota of the environment replaces the 5 MiB of the file;
/// `storage` says it comes from the environment; `set_storage_limits`
/// refuses any other total quota (one byte more or less, none) with
/// `total_quota_locked`, and accepts the other limits with the same total;
/// the quota is enforced.
#[tokio::test]
async fn the_protocol_cannot_change_it() {
    let data = tempfile::tempdir().unwrap();
    let (admin_client, chief_client) = (Client::new(), Client::new());
    let config = two_admins(&admin_client, &chief_client);
    let server = start_imposed(config, data.path()).await;
    let address = server.local_addr();
    let mut admin = Session::open(address, &admin_client, "admin").await;
    let report = fetch(&mut admin).await.unwrap();
    assert_eq!(report.limits.total_quota_bytes, Some(imposed()));
    assert_eq!(report.total_quota_source, QuotaSource::Environment);
    for total in [Some(2 * MIB - 1), Some(2 * MIB + 1), None] {
        assert_eq!(
            set_limits(&mut admin, quotas(total, None)).await,
            Err(ErrorCode::TotalQuotaLocked),
            "{total:?}"
        );
    }
    let same = quotas(Some(2 * MIB), Some(MIB));
    assert_eq!(set_limits(&mut admin, same).await, Ok(()));
    let limits = fetch(&mut admin).await.unwrap().limits;
    assert_eq!(limits, same);
    let general = admin.channel("général");
    let over = admin.begin(general, file("gros.bin", 2 * MIB + 1)).await;
    assert_eq!(
        over,
        Err(ErrorCode::StorageQuotaReached {
            scope: QuotaScope::Server
        })
    );
    assert!(
        admin
            .begin(general, file("plein.bin", 2 * MIB))
            .await
            .is_ok()
    );
    let mut chief = chief_client.connect(address, "chef", None).await.unwrap();
    assert_configuration_locked(&mut chief).await;
    server.shutdown().await;
}

/// `apply_config` (the MCP) cannot change the total quota, and can change
/// the other limits.
async fn assert_configuration_locked(chief: &mut disvoice_client_core::Connection) {
    let current = chief.get_config().await.unwrap();
    let text = current.toml.as_str();
    assert!(text.contains("total_quota_mb = 2\n"), "{text}");
    let other = ConfigText::new(text.replace("total_quota_mb = 2\n", "total_quota_mb = 3\n"));
    let refused = chief
        .apply_config(other.unwrap(), current.revision, DeletionPolicy::Refuse)
        .await;
    let Err(ConnectionError::Rejected(ErrorCode::InvalidConfig { message, .. })) = refused else {
        panic!("refusal expected: {refused:?}");
    };
    assert!(message.contains("DISVOICE_TOTAL_QUOTA_MB"), "{message}");
    let member = text.replace("member_quota_mb = 1\n", "member_quota_mb = 4\n");
    chief
        .apply_config(
            ConfigText::new(member).unwrap(),
            current.revision,
            DeletionPolicy::Refuse,
        )
        .await
        .unwrap();
    let text = chief.get_config().await.unwrap().toml.as_str().to_owned();
    assert!(text.contains("member_quota_mb = 4\n"), "{text}");
    assert!(text.contains("total_quota_mb = 2\n"), "{text}");
}

/// F271: with a mirror file, the quota of the environment is written into
/// the file at startup; an edit of `total_quota_mb` in the file is refused
/// (the file is not applied), an edit of the other limits is applied.
#[tokio::test]
async fn the_mirror_file_cannot_change_it() {
    logs();
    let paths = Paths::new();
    let admin = Client::new();
    paths.write(&mirror_file(&admin, "[storage]\ntotal_quota_mb = 5\n"));
    let options = ServerOptions {
        poll_interval: POLL,
        total_quota: Some(imposed()),
        ..ServerOptions::mirrored(paths.file.clone(), paths.data.clone())
    };
    let server = start(options).await.expect("server start");
    let written = paths
        .file_until(|text| text.contains("total_quota_mb = 2\n"))
        .await;
    paths.write(&written.replace("total_quota_mb = 2\n", "total_quota_mb = 7\n"));
    let path = paths.file.display().to_string();
    log_until(|line| line.contains(&path) && line.contains("DISVOICE_TOTAL_QUOTA_MB")).await;
    tokio::time::sleep(SETTLE).await;
    let mut chief = admin
        .connect(server.local_addr(), "chef", None)
        .await
        .unwrap();
    let text = chief.get_config().await.unwrap().toml.as_str().to_owned();
    assert!(text.contains("total_quota_mb = 2\n"), "{text}");
    let member = written.replace(
        "total_quota_mb = 2\n",
        "total_quota_mb = 2\nmember_quota_mb = 1\n",
    );
    paths.write(&member);
    let limits = loop {
        let text = chief.get_config().await.unwrap().toml.as_str().to_owned();
        if text.contains("member_quota_mb = 1\n") {
            break text;
        }
        tokio::time::sleep(POLL).await;
    };
    assert!(limits.contains("total_quota_mb = 2\n"), "{limits}");
    server.shutdown().await;
}

/// F271: an invalid `DISVOICE_TOTAL_QUOTA_MB` stops the server before it
/// starts, with the name of the variable.
#[test]
fn an_invalid_value_stops_the_server() {
    let dir = tempfile::tempdir().unwrap();
    for value in ["beaucoup", "0", "-3"] {
        let output = std::process::Command::new(env!("CARGO_BIN_EXE_disvoice-server"))
            .env("DISVOICE_TOTAL_QUOTA_MB", value)
            .arg("--config")
            .arg(dir.path().join("disvoice.toml"))
            .arg("--data-dir")
            .arg(dir.path().join("data"))
            .output()
            .unwrap();
        assert!(!output.status.success(), "{value}");
        let error = String::from_utf8_lossy(&output.stderr);
        assert!(
            error.contains("DISVOICE_TOTAL_QUOTA_MB"),
            "{value}: {error}"
        );
        assert!(!dir.path().join("data").exists(), "{value}");
    }
}
