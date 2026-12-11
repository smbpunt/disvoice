//! Storage seen by admins: retention, quotas, alert, view and cleanups
//! (F255 to F260).

use serde::{Deserialize, Serialize};

use crate::constants::{MAX_CLEANUP_DAYS, STORAGE_ALERT_PERCENT};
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
}

/// Which quota is reached (F259). In JSON: `"server"` or `"member"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QuotaScope {
    /// Total quota of the server.
    Server,
    /// Quota of the member.
    Member,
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

/// Storage settings of the server (F259).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct StorageLimits {
    /// Maximum size of a file.
    pub max_file_bytes: MaxFileSize,
    /// Total quota of the server; `null`: none.
    pub total_quota_bytes: Option<QuotaBytes>,
    /// Quota of each member, admins excepted; `null`: none.
    pub member_quota_bytes: Option<QuotaBytes>,
}

/// Storage alert shown to admins (F260).
///
/// In JSON: `{"kind":"none"}` or
/// `{"kind":"near_limit","quota":85,"disk":null}`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum StorageAlert {
    /// Below the threshold; always the value sent to a member.
    #[default]
    None,
    /// Total quota or disk at `STORAGE_ALERT_PERCENT` or more.
    NearLimit(NearLimit),
}

/// Shares of the total quota and of the disk used, at least one of them at
/// `STORAGE_ALERT_PERCENT` or more.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "RawNearLimit", into = "RawNearLimit")]
pub struct NearLimit {
    quota: Option<Percent>,
    disk: Option<Percent>,
}

#[derive(Serialize, Deserialize)]
struct RawNearLimit {
    quota: Option<Percent>,
    disk: Option<Percent>,
}

impl NearLimit {
    /// Validates and builds the alert.
    pub fn new(quota: Option<Percent>, disk: Option<Percent>) -> Result<Self, ValidationError> {
        let reached =
            |share: Option<Percent>| share.is_some_and(|p| p.get() >= STORAGE_ALERT_PERCENT);
        if reached(quota) || reached(disk) {
            Ok(Self { quota, disk })
        } else {
            Err(ValidationError::Inconsistent { field: "alert" })
        }
    }

    /// Share of the total quota used; `None` without a total quota.
    pub fn quota(self) -> Option<Percent> {
        self.quota
    }

    /// Share of the disk of the data folder used; `None` if unknown.
    pub fn disk(self) -> Option<Percent> {
        self.disk
    }
}

impl TryFrom<RawNearLimit> for NearLimit {
    type Error = ValidationError;
    fn try_from(raw: RawNearLimit) -> Result<Self, Self::Error> {
        Self::new(raw.quota, raw.disk)
    }
}

impl From<NearLimit> for RawNearLimit {
    fn from(alert: NearLimit) -> Self {
        Self {
            quota: alert.quota,
            disk: alert.disk,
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
/// `{"kind":"files_older_than","days":30}`, `{"kind":"file","file_id":5}` or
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
}

impl From<CleanupAction> for CleanupTarget {
    fn from(action: CleanupAction) -> Self {
        match action {
            CleanupAction::ChannelMessages { channel_id } => Self::ChannelMessages { channel_id },
            CleanupAction::ChannelFiles { channel_id } => Self::ChannelFiles { channel_id },
            CleanupAction::FilesOlderThan { days } => Self::FilesOlderThan { days },
            CleanupAction::File { file_id } => Self::File { file_id },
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
