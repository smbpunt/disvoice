//! Tool call received from the LLM: name and JSON arguments, validated into
//! protocol types before anything is sent to the server.

use disvoice_protocol::{
    BanDuration, BanSeconds, ConfigRevision, ConfigText, DeletionPolicy, Id, MAX_CONFIG_BYTES,
    PublicKey, UserId,
};
use serde::de::DeserializeOwned;
use serde_json::Value;

use super::spec::{
    ApplyArguments, BanArguments, NoArguments, PlanArguments, ToolName, UnbanArguments,
    UserArguments,
};

/// Validated tool call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ToolCall {
    /// Read the current configuration.
    ReadConfig,
    /// Say what `toml` would change.
    PlanConfig {
        /// Configuration voulue.
        toml: ConfigText,
        /// Revision read.
        base_revision: ConfigRevision,
    },
    /// Appliquer `toml`.
    ApplyConfig {
        /// Configuration voulue.
        toml: ConfigText,
        /// Revision read.
        base_revision: ConfigRevision,
        /// Deletions accepted or refused.
        deletions: DeletionPolicy,
    },
    /// List connected users.
    ListUsers,
    /// Expulser un utilisateur.
    Kick {
        /// User kicked.
        user_id: UserId,
    },
    /// Bannir un utilisateur.
    Ban {
        /// Utilisateur banni.
        user_id: UserId,
        /// Permanent or temporary.
        duration: BanDuration,
    },
    /// Unban an identity.
    Unban {
        /// Public key of the identity.
        public_key: PublicKey,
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
    }
}

fn decode<T: DeserializeOwned>(arguments: Value) -> Result<T, String> {
    serde_json::from_value(arguments).map_err(|error| error.to_string())
}

fn apply(arguments: ApplyArguments) -> Result<ToolCall, String> {
    let deletions = if arguments.allow_deletions {
        DeletionPolicy::Allow
    } else {
        DeletionPolicy::Refuse
    };
    Ok(ToolCall::ApplyConfig {
        toml: config_text(arguments.toml)?,
        base_revision: revision(&arguments.base_revision)?,
        deletions,
    })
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
    Id::new(id).map_err(|error| format!("user_id : {error}"))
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
            panic!("appel inattendu : {call:?}");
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
            other => panic!("refus attendu : {other:?}"),
        };
        assert!(refused("kick", json!({})).contains("user_id"));
        assert!(refused("kick", json!({ "user_id": 0 })).contains("user_id"));
        assert!(refused("list_users", json!({ "all": true })).contains("all"));
        assert!(refused("unban", json!({ "public_key": "zz" })).contains("public_key"));
        let toml = json!({ "toml": "", "base_revision": REVISION });
        assert!(refused("plan_config", toml).contains("toml"));
        let revision = json!({ "toml": "x = 1", "base_revision": "abc" });
        assert!(refused("plan_config", revision).contains("read_config"));
        let ban = json!({ "user_id": 2, "duration_seconds": 0 });
        assert!(refused("ban", ban).contains("duration_seconds"));
    }
}
