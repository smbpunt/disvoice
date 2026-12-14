//! Tool call received from the LLM: name and JSON arguments, validated into
//! protocol types before anything is sent to the server.

use disvoice_protocol::{
    BanDuration, BanSeconds, CleanupAction, ConfigRevision, ConfigText, DeletionPolicy, Id,
    MAX_CONFIG_BYTES, PublicKey, UserId,
};
use serde::de::DeserializeOwned;
use serde_json::Value;

use super::arguments::{
    ApplyArguments, ApplyCleanupArguments, BanArguments, NoArguments, PlanArguments,
    PlanCleanupArguments, UnbanArguments, UserArguments,
};
use super::cleanup::{CleanupFields, cleanup_action, identifier_error};
use super::spec::ToolName;

/// Validated tool call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ToolCall {
    /// Read the current configuration.
    ReadConfig,
    /// Say what `toml` would change.
    PlanConfig {
        /// Wanted configuration.
        toml: ConfigText,
        /// Revision read.
        base_revision: ConfigRevision,
    },
    /// Apply `toml`.
    ApplyConfig {
        /// Wanted configuration.
        toml: ConfigText,
        /// Revision read.
        base_revision: ConfigRevision,
        /// Deletions accepted or refused.
        deletions: DeletionPolicy,
    },
    /// List connected users.
    ListUsers,
    /// Kick a user.
    Kick {
        /// User kicked.
        user_id: UserId,
    },
    /// Ban a user.
    Ban {
        /// Banned user.
        user_id: UserId,
        /// Permanent or temporary.
        duration: BanDuration,
    },
    /// Unban an identity.
    Unban {
        /// Public key of the identity.
        public_key: PublicKey,
    },
    /// Read the view of the storage.
    ReadStorage,
    /// Say what a cleanup would remove.
    PlanCleanup {
        /// Cleanup.
        target: CleanupAction,
    },
    /// Perform a cleanup.
    ApplyCleanup {
        /// Cleanup.
        target: CleanupAction,
        /// Deletions accepted or refused.
        deletions: DeletionPolicy,
    },
}

/// Tool call refused before anything is sent to the server.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ToolError {
    /// No tool of that name.
    #[error("outil inconnu : {0}")]
    UnknownTool(String),
    /// Missing, extra or out-of-range arguments.
    #[error("arguments de {tool} invalides : {reason}", tool = .tool.as_str())]
    InvalidArguments {
        /// Tool called.
        tool: ToolName,
        /// What is wrong, in plain words.
        reason: String,
    },
}

impl ToolCall {
    /// Validates a call: `arguments` is the JSON object sent by the LLM
    /// (`null` counts as an empty object).
    pub fn parse(name: &str, arguments: Value) -> Result<Self, ToolError> {
        let tool = ToolName::from_name(name).ok_or_else(|| ToolError::UnknownTool(name.into()))?;
        let arguments = match arguments {
            Value::Null => Value::Object(serde_json::Map::new()),
            other => other,
        };
        build(tool, arguments).map_err(|reason| ToolError::InvalidArguments { tool, reason })
    }

    /// Tool called.
    pub fn tool(&self) -> ToolName {
        match self {
            ToolCall::ReadConfig => ToolName::ReadConfig,
            ToolCall::PlanConfig { .. } => ToolName::PlanConfig,
            ToolCall::ApplyConfig { .. } => ToolName::ApplyConfig,
            ToolCall::ListUsers => ToolName::ListUsers,
            ToolCall::Kick { .. } => ToolName::Kick,
            ToolCall::Ban { .. } => ToolName::Ban,
            ToolCall::Unban { .. } => ToolName::Unban,
            ToolCall::ReadStorage => ToolName::ReadStorage,
            ToolCall::PlanCleanup { .. } => ToolName::PlanCleanup,
            ToolCall::ApplyCleanup { .. } => ToolName::ApplyCleanup,
        }
    }
}

/// Reads the arguments of `tool`; the error says what is wrong.
fn build(tool: ToolName, arguments: Value) -> Result<ToolCall, String> {
    match tool {
        ToolName::ReadConfig => decode::<NoArguments>(arguments).map(|_| ToolCall::ReadConfig),
        ToolName::ListUsers => decode::<NoArguments>(arguments).map(|_| ToolCall::ListUsers),
        ToolName::PlanConfig => {
            let PlanArguments {
                toml,
                base_revision,
            } = decode(arguments)?;
            Ok(ToolCall::PlanConfig {
                toml: config_text(toml)?,
                base_revision: revision(&base_revision)?,
            })
        }
        ToolName::ApplyConfig => apply(decode(arguments)?),
        ToolName::Kick => {
            let UserArguments { user_id } = decode(arguments)?;
            Ok(ToolCall::Kick {
                user_id: user(user_id)?,
            })
        }
        ToolName::Ban => ban(decode(arguments)?),
        ToolName::Unban => {
            let UnbanArguments { public_key } = decode(arguments)?;
            let public_key = PublicKey::from_hex(public_key.trim())
                .map_err(|error| format!("public_key : {error}"))?;
            Ok(ToolCall::Unban { public_key })
        }
        ToolName::ReadStorage => decode::<NoArguments>(arguments).map(|_| ToolCall::ReadStorage),
        ToolName::PlanCleanup => {
            let arguments: PlanCleanupArguments = decode(arguments)?;
            let fields = CleanupFields {
                kind: arguments.kind,
                channel_id: arguments.channel_id,
                days: arguments.days,
                file_id: arguments.file_id,
            };
            Ok(ToolCall::PlanCleanup {
                target: cleanup_action(fields)?,
            })
        }
        ToolName::ApplyCleanup => apply_cleanup(decode(arguments)?),
    }
}

fn decode<T: DeserializeOwned>(arguments: Value) -> Result<T, String> {
    serde_json::from_value(arguments).map_err(|error| error.to_string())
}

fn apply(arguments: ApplyArguments) -> Result<ToolCall, String> {
    Ok(ToolCall::ApplyConfig {
        toml: config_text(arguments.toml)?,
        base_revision: revision(&arguments.base_revision)?,
        deletions: deletions(arguments.allow_deletions),
    })
}

fn apply_cleanup(arguments: ApplyCleanupArguments) -> Result<ToolCall, String> {
    let fields = CleanupFields {
        kind: arguments.kind,
        channel_id: arguments.channel_id,
        days: arguments.days,
        file_id: arguments.file_id,
    };
    Ok(ToolCall::ApplyCleanup {
        target: cleanup_action(fields)?,
        deletions: deletions(arguments.allow_deletions),
    })
}

fn deletions(allow: bool) -> DeletionPolicy {
    if allow {
        DeletionPolicy::Allow
    } else {
        DeletionPolicy::Refuse
    }
}

fn ban(arguments: BanArguments) -> Result<ToolCall, String> {
    let duration = match arguments.duration_seconds {
        None => BanDuration::Permanent,
        Some(seconds) => BanDuration::Temporary {
            seconds: BanSeconds::new(seconds)
                .map_err(|error| format!("duration_seconds : {error}"))?,
        },
    };
    Ok(ToolCall::Ban {
        user_id: user(arguments.user_id)?,
        duration,
    })
}

fn config_text(toml: String) -> Result<ConfigText, String> {
    ConfigText::new(toml).map_err(|error| {
        format!("toml : {error} (texte non vide, {MAX_CONFIG_BYTES} octets au plus)")
    })
}

fn revision(text: &str) -> Result<ConfigRevision, String> {
    ConfigRevision::from_hex(text.trim())
        .map_err(|error| format!("base_revision : {error} ; la reprendre de read_config"))
}

fn user(id: u64) -> Result<UserId, String> {
    Id::new(id).map_err(|_| identifier_error("user_id"))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    const REVISION: &str = "00000000000000000000000000000000000000000000000000000000000000ff";

    #[test]
    fn calls_are_validated_into_protocol_types() {
        assert_eq!(
            ToolCall::parse("read_config", Value::Null),
            Ok(ToolCall::ReadConfig)
        );
        let call = ToolCall::parse(
            "apply_config",
            json!({ "toml": "config_version = 2\n", "base_revision": REVISION }),
        )
        .unwrap();
        let ToolCall::ApplyConfig { deletions, .. } = call else {
            panic!("unexpected call: {call:?}");
        };
        assert_eq!(deletions, DeletionPolicy::Refuse, "refused by default");
        let call = ToolCall::parse("ban", json!({ "user_id": 4, "duration_seconds": 60 }));
        assert_eq!(call.unwrap().tool(), ToolName::Ban);
    }

    #[test]
    fn bad_calls_are_refused_with_a_reason() {
        assert_eq!(
            ToolCall::parse("drop", json!({})),
            Err(ToolError::UnknownTool("drop".into()))
        );
        let refused = |name: &str, arguments: Value| match ToolCall::parse(name, arguments) {
            Err(ToolError::InvalidArguments { reason, .. }) => reason,
            other => panic!("refusal expected: {other:?}"),
        };
        assert!(refused("kick", json!({})).contains("user_id"));
        assert_eq!(
            refused("kick", json!({ "user_id": 0 })),
            "user_id : identifiant invalide, un entier à partir de 1 est attendu"
        );
        assert!(refused("list_users", json!({ "all": true })).contains("all"));
        assert!(refused("unban", json!({ "public_key": "zz" })).contains("public_key"));
        let toml = json!({ "toml": "", "base_revision": REVISION });
        assert!(refused("plan_config", toml).contains("toml"));
        let revision = json!({ "toml": "x = 1", "base_revision": "abc" });
        assert!(refused("plan_config", revision).contains("read_config"));
        let ban = json!({ "user_id": 2, "duration_seconds": 0 });
        assert!(refused("ban", ban).contains("duration_seconds"));
        let cleanup = json!({ "kind": "channel_files" });
        assert!(refused("plan_cleanup", cleanup).contains("channel_id"));
        let expected = "identifiant invalide, un entier à partir de 1 est attendu";
        for bad in [json!(-1), json!(2.5), json!("3")] {
            let cleanup = json!({ "kind": "channel_files", "channel_id": bad });
            assert_eq!(
                refused("plan_cleanup", cleanup),
                format!("channel_id : {expected}"),
                "{bad}"
            );
            let file = json!({ "kind": "file", "file_id": bad, "allow_deletions": true });
            assert_eq!(
                refused("apply_cleanup", file),
                format!("file_id : {expected}")
            );
            let kick = json!({ "user_id": bad });
            assert_eq!(refused("kick", kick), format!("user_id : {expected}"));
        }
        let cleanup = json!({ "kind": "drop_all" });
        assert!(refused("apply_cleanup", cleanup).contains("drop_all"));
    }

    /// The schema allows `null` for an optional identifier: it reads as
    /// absent, while 0, -1, 2.5 and "3" stay refused.
    #[test]
    fn null_identifiers_read_as_absent() {
        let days = disvoice_protocol::Days::new(30).unwrap();
        let plan =
            json!({ "kind": "files_older_than", "days": 30, "channel_id": null, "file_id": null });
        assert_eq!(
            ToolCall::parse("plan_cleanup", plan),
            Ok(ToolCall::PlanCleanup {
                target: CleanupAction::FilesOlderThan { days }
            })
        );
        let apply = json!({ "kind": "files_older_than", "days": 30, "channel_id": null, "file_id": null, "allow_deletions": true });
        assert_eq!(
            ToolCall::parse("apply_cleanup", apply),
            Ok(ToolCall::ApplyCleanup {
                target: CleanupAction::FilesOlderThan { days },
                deletions: DeletionPolicy::Allow,
            })
        );
        let expected = "identifiant invalide, un entier à partir de 1 est attendu";
        for bad in [json!(0), json!(-1), json!(2.5), json!("3")] {
            let channel = json!({ "kind": "channel_messages", "channel_id": bad, "file_id": null });
            let file = json!({ "kind": "file", "file_id": bad, "channel_id": null });
            for (arguments, field) in [(channel, "channel_id"), (file, "file_id")] {
                match ToolCall::parse("plan_cleanup", arguments) {
                    Err(ToolError::InvalidArguments { reason, .. }) => {
                        assert_eq!(reason, format!("{field} : {expected}"), "{bad}");
                    }
                    other => panic!("refusal expected for {bad}: {other:?}"),
                }
            }
        }
    }
}
