//! Storage seen by admins: retention, quotas, alert, view and cleanups
//! (F255 to F260).

use serde::{Deserialize, Serialize};

use crate::constants::{DEFAULT_STORAGE_ALERT_PERCENT, MAX_CLEANUP_DAYS};
use crate::error::ValidationError;
use crate::types::bounded::{BoundedInt, RangeRule};
use crate::types::files::{FileName, FileSize, MaxFileSize};
use crate::types::ids::{ChannelId, FileId, MessageId};
use crate::types::text::Nickname;
use crate::types::values::Timestamp;

/// How long a channel keeps its files or its messages (F258). In JSON:
/// `"forever"`, `"days_7"`, `"days_30"`, `"days_90"` or `"days_365"`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Retention {
    /// Kept until removed by hand; default value.
    #[default]
    Forever,
    /// 7 days.
    #[serde(rename = "days_7")]
    Days7,
    /// 30 days.
    #[serde(rename = "days_30")]
    Days30,
    /// 90 days.
    #[serde(rename = "days_90")]
    Days90,
    /// 365 days.
    #[serde(rename = "days_365")]
    Days365,
    /// Said by a newer version: read, never written (F622).
    #[serde(other, skip_serializing)]
    Unknown,
}

/// Which quota is reached (F259). In JSON: `"server"` or `"member"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QuotaScope {
    /// Total quota of the server.
    Server,
    /// Quota of the member.
    Member,
    /// Said by a newer version: read, never written (F622).
    #[serde(other, skip_serializing)]
    Unknown,
}

/// Rule for an age in days: 1 to 3,650.
#[derive(Debug)]
pub enum DaysRule {}
impl RangeRule for DaysRule {
    const FIELD: &'static str = "days";
    const MIN: u64 = 1;
    const MAX: u64 = MAX_CLEANUP_DAYS;
}

/// Age in days (cleanup of the files older than N days, F256).
pub type Days = BoundedInt<DaysRule>;

/// Rule for a share: 0 to 100.
#[derive(Debug)]
pub enum PercentRule {}
impl RangeRule for PercentRule {
    const FIELD: &'static str = "percent";
    const MIN: u64 = 0;
    const MAX: u64 = 100;
}

/// Share, in percent.
pub type Percent = BoundedInt<PercentRule>;

/// Rule for a quota: at least 1 byte (no quota is `null`, never 0).
#[derive(Debug)]
pub enum QuotaRule {}
impl RangeRule for QuotaRule {
    const FIELD: &'static str = "quota_bytes";
    const MIN: u64 = 1;
    const MAX: u64 = u64::MAX;
}

/// Quota, in bytes.
pub type QuotaBytes = BoundedInt<QuotaRule>;

/// Rule for the alert threshold: 1 to 100 percent (F267).
#[derive(Debug)]
pub enum AlertPercentRule {}
impl RangeRule for AlertPercentRule {
    const FIELD: &'static str = "alert_percent";
    const MIN: u64 = 1;
    const MAX: u64 = 100;
}

/// Share of the total quota or of the disk from which admins are alerted
/// (F260, F267).
pub type AlertPercent = BoundedInt<AlertPercentRule>;

impl BoundedInt<AlertPercentRule> {
    /// Threshold of a server never set: `DEFAULT_STORAGE_ALERT_PERCENT`.
    pub const DEFAULT: Self = Self::constant(DEFAULT_STORAGE_ALERT_PERCENT);
}

impl Default for AlertPercent {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// Storage settings of the server (F259, F267).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct StorageLimits {
    /// Maximum size of a file.
    pub max_file_bytes: MaxFileSize,
    /// Total quota of the server; `null`: none.
    pub total_quota_bytes: Option<QuotaBytes>,
    /// Quota of each member, admins excepted; `null`: none.
    pub member_quota_bytes: Option<QuotaBytes>,
    /// Threshold of the storage alert.
    pub alert_percent: AlertPercent,
}

/// Where the total quota comes from (F271). In JSON: `"settings"` or
/// `"environment"`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QuotaSource {
    /// Set by admins (client, configuration file, MCP).
    #[default]
    Settings,
    /// Set by an environment variable of the server: not modifiable by
    /// the protocol nor by the configuration file.
    Environment,
    /// Said by a newer version: read, never written (F622).
    #[serde(other, skip_serializing)]
    Unknown,
}

/// Storage alert shown to admins (F260).
///
/// In JSON: `{"kind":"none"}` or
/// `{"kind":"near_limit","quota":85,"disk":null,"threshold":80}`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum StorageAlert {
    /// Below the threshold; always the value sent to a member.
    #[default]
    None,
    /// Total quota or disk at the threshold or more.
    NearLimit(NearLimit),
    /// Said by a newer version: read, never written (F622).
    #[serde(other, skip_serializing)]
    Unknown,
}

/// Shares of the total quota and of the disk used, at least one of them at
/// `threshold` or more, and the threshold in force (F267).
///
/// Kept as bytes (all three are at most 100): a `welcome` carries it, and
/// typed fields would make every server message bigger.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "RawNearLimit", into = "RawNearLimit")]
pub struct NearLimit {
    quota: Option<u8>,
    disk: Option<u8>,
    threshold: u8,
}

#[derive(Serialize, Deserialize)]
struct RawNearLimit {
    quota: Option<Percent>,
    disk: Option<Percent>,
    threshold: AlertPercent,
}

/// A share or a threshold as a byte: both are at most 100.
fn byte(value: u64) -> u8 {
    u8::try_from(value).unwrap_or(u8::MAX)
}

impl NearLimit {
    /// Validates and builds the alert.
    pub fn new(
        quota: Option<Percent>,
        disk: Option<Percent>,
        threshold: AlertPercent,
    ) -> Result<Self, ValidationError> {
        let reached = |share: Option<Percent>| share.is_some_and(|p| p.get() >= threshold.get());
        if reached(quota) || reached(disk) {
            Ok(Self {
                quota: quota.map(|share| byte(share.get())),
                disk: disk.map(|share| byte(share.get())),
                threshold: byte(threshold.get()),
            })
        } else {
            Err(ValidationError::Inconsistent { field: "alert" })
        }
    }

    // The three fields come from validated values (`new`): rebuilding them
    // cannot fail.

    /// Threshold in force when the alert was computed.
    pub fn threshold(self) -> AlertPercent {
        AlertPercent::constant(u64::from(self.threshold))
    }

    /// Share of the total quota used; `None` without a total quota.
    pub fn quota(self) -> Option<Percent> {
        self.quota.map(|share| Percent::constant(u64::from(share)))
    }

    /// Share of the disk of the data folder used; `None` if unknown.
    pub fn disk(self) -> Option<Percent> {
        self.disk.map(|share| Percent::constant(u64::from(share)))
    }
}

impl TryFrom<RawNearLimit> for NearLimit {
    type Error = ValidationError;
    fn try_from(raw: RawNearLimit) -> Result<Self, Self::Error> {
        Self::new(raw.quota, raw.disk, raw.threshold)
    }
}

impl From<NearLimit> for RawNearLimit {
    fn from(alert: NearLimit) -> Self {
        Self {
            quota: alert.quota(),
            disk: alert.disk(),
            threshold: alert.threshold(),
        }
    }
}

/// Weight of a channel (F255).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChannelStorage {
    /// Channel.
    pub channel_id: ChannelId,
    /// Number of messages.
    pub messages: u64,
    /// Number of files.
    pub files: u64,
    /// Size of its files, in bytes.
    pub bytes: u64,
}

/// File of the list of the largest (F255).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredFile {
    /// File.
    pub file_id: FileId,
    /// Channel of its message.
    pub channel_id: ChannelId,
    /// Its message.
    pub message_id: MessageId,
    /// Name.
    pub name: FileName,
    /// Size.
    pub size: FileSize,
    /// Current nickname of the author of the message.
    pub author_nickname: Nickname,
    /// Date of the message.
    pub created_at: Timestamp,
}

/// What a cleanup removes (F256, F258).
///
/// In JSON: `{"kind":"channel_messages","channel_id":2}`,
/// `{"kind":"channel_files","channel_id":2}`,
/// `{"kind":"files_older_than","days":30}`, `{"kind":"file","file_id":5}`,
/// `{"kind":"direct_messages_older_than","days":30}` or
/// `{"kind":"retention","channel_id":2,"keep_files":…,"keep_messages":…}`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CleanupTarget {
    /// All the messages of the channel, pinned included, and their files.
    ChannelMessages {
        /// Channel.
        channel_id: ChannelId,
    },
    /// The files of the channel; the messages stay.
    ChannelFiles {
        /// Channel.
        channel_id: ChannelId,
    },
    /// The files of the messages older than this, on the whole server.
    FilesOlderThan {
        /// Age.
        days: Days,
    },
    /// A single file.
    File {
        /// File.
        file_id: FileId,
    },
    /// The direct messages older than this, pinned spared, and their files
    /// (F370).
    DirectMessagesOlderThan {
        /// Age.
        days: Days,
    },
    /// What these retention settings would remove right away; only for
    /// `plan_cleanup`.
    Retention {
        /// Channel.
        channel_id: ChannelId,
        /// Retention of the files.
        keep_files: Retention,
        /// Retention of the messages.
        keep_messages: Retention,
    },
}

/// Cleanup that `apply_cleanup` performs: every [`CleanupTarget`] but
/// `retention`, which a frame of `apply_cleanup` cannot carry.
///
/// In JSON: the same shapes as the matching [`CleanupTarget`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CleanupAction {
    /// All the messages of the channel, pinned included, and their files.
    ChannelMessages {
        /// Channel.
        channel_id: ChannelId,
    },
    /// The files of the channel; the messages stay.
    ChannelFiles {
        /// Channel.
        channel_id: ChannelId,
    },
    /// The files of the messages older than this, on the whole server.
    FilesOlderThan {
        /// Age.
        days: Days,
    },
    /// A single file.
    File {
        /// File.
        file_id: FileId,
    },
    /// The direct messages older than this, pinned spared, and their files
    /// (F370).
    DirectMessagesOlderThan {
        /// Age.
        days: Days,
    },
}

impl From<CleanupAction> for CleanupTarget {
    fn from(action: CleanupAction) -> Self {
        match action {
            CleanupAction::ChannelMessages { channel_id } => Self::ChannelMessages { channel_id },
            CleanupAction::ChannelFiles { channel_id } => Self::ChannelFiles { channel_id },
            CleanupAction::FilesOlderThan { days } => Self::FilesOlderThan { days },
            CleanupAction::File { file_id } => Self::File { file_id },
            CleanupAction::DirectMessagesOlderThan { days } => {
                Self::DirectMessagesOlderThan { days }
            }
        }
    }
}

/// What a cleanup removes or removed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CleanupCount {
    /// Messages.
    pub messages: u64,
    /// Files.
    pub files: u64,
    /// Bytes of these files.
    pub bytes: u64,
}
