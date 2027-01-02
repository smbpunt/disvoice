//! Server configuration exchanged over the protocol (F87 to F89): bounded
//! TOML text, changes of a plan and deletion policy.

use std::fmt;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::constants::{MAX_CHANGE_SUMMARY_CHARS, MAX_CONFIG_BYTES};
use crate::error::ValidationError;
use crate::types::text::{BoundedText, Edges, Lines, TextRule};

/// TOML configuration, 1 to 32,768 bytes, without control characters other
/// than line feed, carriage return and tab: it fits in a 64 KiB frame, JSON
/// escaping included. In JSON: a string.
#[derive(Clone, PartialEq, Eq)]
pub struct ConfigText(String);

impl ConfigText {
    /// Validates and builds the text.
    pub fn new(value: impl Into<String>) -> Result<Self, ValidationError> {
        let value = value.into();
        if value.is_empty() {
            return Err(ValidationError::TooShort {
                field: "toml",
                min: 1,
                actual: 0,
            });
        }
        if value
            .chars()
            .any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t'))
        {
            return Err(ValidationError::ControlCharacter { field: "toml" });
        }
        if value.len() > MAX_CONFIG_BYTES {
            return Err(ValidationError::TooLong {
                field: "toml",
                max: MAX_CONFIG_BYTES,
                actual: value.len(),
            });
        }
        Ok(Self(value))
    }

    /// Content of the text.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Returns the underlying string.
    pub fn into_inner(self) -> String {
        self.0
    }
}

impl fmt::Debug for ConfigText {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "ConfigText({} bytes)", self.0.len())
    }
}

impl fmt::Display for ConfigText {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl Serialize for ConfigText {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.0)
    }
}

impl<'de> Deserialize<'de> for ConfigText {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(deserializer)?;
        Self::new(raw).map_err(serde::de::Error::custom)
    }
}

/// Rule for the summary of a change: 1 to 512 characters, one line.
#[derive(Debug)]
pub enum ChangeSummaryRule {}
impl TextRule for ChangeSummaryRule {
    const FIELD: &'static str = "summary";
    const MIN_CHARS: usize = 1;
    const MAX_CHARS: usize = MAX_CHANGE_SUMMARY_CHARS;
    const LINES: Lines = Lines::Single;
    const EDGES: Edges = Edges::Trimmed;
}

/// Plain-language sentence describing a change, for example "supprime
/// #général et ses 340 messages" (F88).
pub type ChangeSummary = BoundedText<ChangeSummaryRule>;

/// Kind of a plan change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChangeAction {
    /// Element created (role, channel, category, admin, ban).
    Create,
    /// Element modified (name, position, setting, end of a ban).
    Modify,
    /// Element deleted (role, channel and its history, category, admin,
    /// ban).
    Delete,
    /// Change taken into account only at restart (network).
    Restart,
    /// What the other changes do to a channel: more roles see it. Nothing to
    /// apply by itself (X212).
    Expose,
    /// Said by a newer version: read, never written (F622).
    #[serde(other, skip_serializing)]
    Unknown,
}

/// A change of a configuration plan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfigChange {
    /// Kind of the change.
    pub action: ChangeAction,
    /// Plain-language description.
    pub summary: ChangeSummary,
}

/// What to do with a plan that deletes something (F89).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeletionPolicy {
    /// Reject the whole plan (`deletions_not_allowed`).
    Refuse,
    /// Apply the deletions.
    Allow,
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use crate::*;

    fn config_text() -> ConfigText {
        ConfigText::new("config_version = 2\n").unwrap()
    }

    fn config_changes() -> Vec<ConfigChange> {
        vec![ConfigChange {
            action: ChangeAction::Delete,
            summary: ChangeSummary::new("supprime #général et ses 340 messages").unwrap(),
        }]
    }

    #[test]
    fn config_text_is_bounded_in_bytes() {
        assert!(ConfigText::new("").is_err());
        assert!(ConfigText::new("a".repeat(MAX_CONFIG_BYTES)).is_ok());
        assert!(ConfigText::new("a".repeat(MAX_CONFIG_BYTES + 1)).is_err());
        // "é" counts as two bytes.
        assert!(ConfigText::new("é".repeat(MAX_CONFIG_BYTES / 2 + 1)).is_err());
        assert!(ConfigText::new("a = 1\r\n\tb = 2\n").is_ok());
        assert!(ConfigText::new("a = \u{1}").is_err());
        let json = format!("\"{}\"", "a".repeat(MAX_CONFIG_BYTES + 1));
        assert!(serde_json::from_str::<ConfigText>(&json).is_err());
    }

    #[test]
    fn summary_is_one_bounded_line() {
        assert!(ChangeSummary::new("supprime #général et ses 340 messages").is_ok());
        assert!(ChangeSummary::new("deux\nlignes").is_err());
        assert!(ChangeSummary::new("a".repeat(MAX_CHANGE_SUMMARY_CHARS + 1)).is_err());
    }

    #[test]
    fn config_messages_shapes() {
        let apply = ClientMessage::Config(ConfigRequest::ApplyConfig {
            toml: config_text(),
            base_revision: ConfigRevision::from_bytes([0xab; 32]),
            deletions: DeletionPolicy::Refuse,
        });
        let value: Value = serde_json::to_value(&apply).unwrap();
        assert_eq!(value["type"], json!("apply_config"));
        assert_eq!(value["base_revision"], json!("ab".repeat(32)));
        assert_eq!(value["deletions"], json!("refuse"));
        let plan = ServerMessage::Config(ConfigEvent::ConfigPlan {
            revision: ConfigRevision::from_bytes([0xab; 32]),
            changes: config_changes(),
        });
        let value: Value = serde_json::to_value(&plan).unwrap();
        assert_eq!(
            value["changes"],
            json!([{"action": "delete", "summary": "supprime #général et ses 340 messages"}])
        );
        let error = ErrorCode::InvalidConfig {
            line: None,
            message: "x".to_owned(),
        };
        assert_eq!(
            serde_json::to_value(&error).unwrap(),
            json!({"code": "invalid_config", "line": null, "message": "x"})
        );
    }

    /// A maximum-size configuration, full of characters to escape, fits in a
    /// WebSocket frame.
    #[test]
    fn largest_config_fits_in_a_frame() {
        let line = "# \"commentaire\"\tcité\n";
        let text: String = line.repeat(MAX_CONFIG_BYTES / line.len());
        let message = ClientFrame {
            request_id: RequestId(u32::MAX),
            message: ClientMessage::Config(ConfigRequest::ApplyConfig {
                toml: ConfigText::new(text).unwrap(),
                base_revision: ConfigRevision::from_bytes([0; 32]),
                deletions: DeletionPolicy::Allow,
            }),
        };
        let json = serde_json::to_string(&message).unwrap();
        assert!(json.len() <= MAX_FRAME_BYTES, "{} bytes", json.len());
    }
}
