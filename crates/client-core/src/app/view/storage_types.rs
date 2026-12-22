//! Storage on screen (F255 to F260): "Storage" tab of the admin menu,
//! deletion shown before its confirmation, retention choice of a channel,
//! alert banner.

use disvoice_protocol::{ChannelId, FileId};

use super::super::intent::{Field, Intent};
use super::types::FieldView;

/// "Storage" tab (F255, F256, F259).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StorageView {
    /// Figures being read.
    pub reading: bool,
    /// Figures read; `None` before the first answer.
    pub figures: Option<StorageFiguresView>,
    /// What really left with the last cleanup, or that its result is
    /// unknown or refused.
    pub outcome: Option<String>,
    /// Limits, once the current ones are read: never typed blind.
    pub limits: Option<StorageLimitsView>,
    /// Days of "files older than".
    pub days: FieldView,
    /// Days of "direct messages older than" (F370).
    pub direct_days: FieldView,
    /// "Refresh".
    pub refresh: Intent,
    /// "Delete" of the files older than the days typed.
    pub older_than: Intent,
    /// "Delete" of the direct messages older than the days typed (F370).
    pub direct_older_than: Intent,
}

/// Limits of the server, starting from its current values (F259, F267,
/// F271).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StorageLimitsView {
    /// Maximum size of a file typed.
    pub max_file: FieldView,
    /// Total quota, typed or set by the environment of the server.
    pub total_quota: TotalQuotaView,
    /// Quota of each member typed.
    pub member_quota: FieldView,
    /// Threshold of the alert typed, in percent.
    pub alert_percent: FieldView,
    /// "Save".
    pub save: Intent,
}

/// Total quota of the server in the limits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TotalQuotaView {
    /// Typed by the admin (F259).
    Typed(FieldView),
    /// Set by the environment of the server, shown without a field (F271).
    Locked {
        /// The quota as a size, or "none".
        value: String,
        /// Says it is set by the environment of the server.
        note: String,
    },
}

impl StorageView {
    /// Field of the tab.
    pub fn field(&self, field: Field) -> Option<&FieldView> {
        match field {
            Field::StorageMaxFile => self.limits.as_ref().map(|limits| &limits.max_file),
            Field::StorageTotalQuota => match &self.limits.as_ref()?.total_quota {
                TotalQuotaView::Typed(field) => Some(field),
                TotalQuotaView::Locked { .. } => None,
            },
            Field::StorageMemberQuota => self.limits.as_ref().map(|limits| &limits.member_quota),
            Field::StorageAlertPercent => self.limits.as_ref().map(|limits| &limits.alert_percent),
            Field::CleanupDays => Some(&self.days),
            Field::CleanupDirectDays => Some(&self.direct_days),
            Field::MemberQuery
            | Field::GroupName
            | Field::Host
            | Field::Port
            | Field::Nickname
            | Field::Password
            | Field::PromptPassword
            | Field::Composer
            | Field::IdentityPath
            | Field::AdminToken
            | Field::NewCategory
            | Field::NewChannel
            | Field::Rename
            | Field::ServerName
            | Field::ServerPassword
            | Field::BanDuration
            | Field::FolderName
            | Field::EmojiSearch
            | Field::Search
            | Field::GifName
            | Field::MemberNickname
            | Field::ProfileNickname
            | Field::ProfileTagline
            | Field::ProfileLink
            | Field::PreviewAllowedDomain
            | Field::PreviewBlockedDomain => None,
        }
    }
}

/// Figures of the storage, as the server read them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StorageFiguresView {
    /// Database, files, GIF library, disk, quotas: label and value.
    pub lines: Vec<StorageLineView>,
    /// Channels, heaviest first.
    pub channels: Vec<StorageChannelView>,
    /// Largest files.
    pub largest: Vec<StoredFileView>,
}

/// Line of the figures.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StorageLineView {
    /// Label.
    pub label: String,
    /// Value.
    pub value: String,
}

/// Weight of a channel and its cleanups.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StorageChannelView {
    /// Channel.
    pub id: ChannelId,
    /// Name.
    pub name: String,
    /// « 1 240 messages · 312 fichiers · 1,4 Go ».
    pub detail: String,
    /// "Empty": shows what it removes; `None` without a message.
    pub empty: Option<Intent>,
    /// "Delete the files": shows what it removes; `None` without a file.
    pub remove_files: Option<Intent>,
}

/// File of the largest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredFileView {
    /// File.
    pub id: FileId,
    /// Name.
    pub name: String,
    /// Size.
    pub size: String,
    /// Channel, author, date.
    pub detail: String,
    /// "Delete": shows what it removes.
    pub remove: Intent,
}

/// Deletion shown before its confirmation (F256, F258).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemovalView {
    /// What leaves, or the request in progress.
    pub text: String,
    /// "Confirm"; `None` while the preview or the cleanup is awaited.
    pub confirm: Option<Intent>,
    /// "Cancel" offered: not once the cleanup is sent.
    pub cancel: bool,
}

/// Retention choice of a channel (F258).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RetentionEditView {
    /// Channel.
    pub channel: ChannelId,
    /// Files kept: the choices.
    pub files: Vec<RetentionOptionView>,
    /// Messages kept: the choices.
    pub messages: Vec<RetentionOptionView>,
    /// "Forever" for both means no automatic cleanup (F270).
    pub hint: String,
    /// "Apply".
    pub apply: Intent,
}

/// One retention choice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RetentionOptionView {
    /// « toujours », « 30 jours »…
    pub label: String,
    /// Chosen.
    pub selected: bool,
    /// Click.
    pub action: Intent,
}

/// Storage alert banner, admins only (F260), that they can close (F267).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StorageAlertView {
    /// « Le stockage du serveur est presque plein. »
    pub text: String,
    /// « Voir le stockage ».
    pub link: String,
    /// Click on the link.
    pub action: Intent,
    /// "Close": hidden 7 days on this client unless the threshold
    /// changes (F267).
    pub close: Intent,
}
