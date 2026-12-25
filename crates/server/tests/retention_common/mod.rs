//! Tools for the tests of T126: `keep` of `[direct_messages]` edited in
//! the configuration, planned or applied, and the storage of the direct
//! messages read by an admin.

#![allow(dead_code)]

use std::time::Duration;

use disvoice_protocol::{
    ChangeAction, ClientMessage, ConfigEvent, ConfigRequest, ConfigRevision, ConfigText,
    DeletionPolicy, DirectStorage, ErrorCode, ServerMessage,
};

use crate::files_common::Session;
use crate::storage_common::fetch;

/// The file with `keep` of `[direct_messages]` set to `value` (`7`,
/// `"forever"`…).
pub fn with_keep(toml: &str, value: &str) -> String {
    let start = toml.find("[direct_messages]").expect("section written");
    let (head, tail) = toml.split_at(start);
    let line = tail.find("\nkeep = ").expect("keep written") + 1;
    let end = tail[line..].find('\n').map_or(tail.len(), |at| line + at);
    format!("{head}{}keep = {value}{}", &tail[..line], &tail[end..])
}

/// Current configuration and its revision.
async fn current(admin: &mut Session) -> (String, ConfigRevision) {
    let (result, _) = admin
        .ask(ClientMessage::Config(ConfigRequest::GetConfig))
        .await;
    result.unwrap();
    let ServerMessage::Config(ConfigEvent::Config { toml, revision }) = admin
        .wait_for(|m| matches!(m, ServerMessage::Config(ConfigEvent::Config { .. })))
        .await
    else {
        unreachable!()
    };
    (toml.as_str().to_owned(), revision)
}

/// Actions of the plan that sets `keep` to `value`, nothing applied.
pub async fn plan_keep(admin: &mut Session, value: &str) -> Vec<ChangeAction> {
    let (toml, base_revision) = current(admin).await;
    let request = ConfigRequest::PlanConfig {
        toml: ConfigText::new(with_keep(&toml, value)).unwrap(),
        base_revision,
    };
    let (result, _) = admin.ask(ClientMessage::Config(request)).await;
    result.unwrap();
    let ServerMessage::Config(ConfigEvent::ConfigPlan { changes, .. }) = admin
        .wait_for(|m| matches!(m, ServerMessage::Config(ConfigEvent::ConfigPlan { .. })))
        .await
    else {
        unreachable!()
    };
    changes.iter().map(|change| change.action).collect()
}

/// Applies `keep = value` with `deletions`: the actions applied, or the
/// refusal.
pub async fn apply_keep(
    admin: &mut Session,
    value: &str,
    deletions: DeletionPolicy,
) -> Result<Vec<ChangeAction>, ErrorCode> {
    let (toml, base_revision) = current(admin).await;
    let request = ConfigRequest::ApplyConfig {
        toml: ConfigText::new(with_keep(&toml, value)).unwrap(),
        base_revision,
        deletions,
    };
    let (result, before) = admin.ask(ClientMessage::Config(request)).await;
    result?;
    let applied = |m: &ServerMessage| match m {
        ServerMessage::Config(ConfigEvent::ConfigApplied { changes, .. }) => {
            Some(changes.iter().map(|change| change.action).collect())
        }
        _ => None,
    };
    if let Some(actions) = before.iter().find_map(applied) {
        return Ok(actions);
    }
    let message = admin.wait_for(|m| applied(m).is_some()).await;
    Ok(applied(&message).expect("applied"))
}

/// The line « Messages privés » of the storage.
pub async fn direct_storage(admin: &mut Session) -> DirectStorage {
    fetch(admin).await.unwrap().direct_messages
}

/// Waits, 5 s at most, until the direct messages count `messages`.
pub async fn direct_messages_until(admin: &mut Session, messages: u64) {
    for _ in 0..100 {
        if direct_storage(admin).await.messages == messages {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("the direct messages never reached {messages}");
}
