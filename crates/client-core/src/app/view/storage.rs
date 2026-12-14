//! Storage on screen (F255 to F260), computed from the admin menu and the
//! server state: figures of the tab, deletion shown, retention of a
//! channel, alert banner shown to admins only.

use disvoice_protocol::{
    ChannelId, ChannelInfo, CleanupAction, Retention, Role, StorageAlert, StorageReport,
};

use super::super::intent::{CleanupChoice, Intent, StorageIntent};
use super::super::panels::admin::AdminPanel;
use super::super::panels::storage::{RETENTIONS, Removal, Removing, Stage};
use super::super::time::TimeZoneChoice;
use super::field_view;
use super::storage_types::{
    RemovalView, RetentionEditView, RetentionOptionView, StorageAlertView, StorageChannelView,
    StorageFiguresView, StorageLimitsView, StorageLineView, StorageView, StoredFileView,
};
use crate::i18n::{Lang, Removed, StorageLabel, StorageText, file_size};
use crate::state::ServerState;

fn storage(action: StorageIntent) -> Intent {
    Intent::Storage(action)
}

/// "Storage" tab, when it is the one displayed.
pub(super) fn tab(
    panel: &AdminPanel,
    state: &ServerState,
    zone: TimeZoneChoice,
    lang: Lang,
) -> StorageView {
    let tab = &panel.storage;
    StorageView {
        reading: tab.reading.is_some(),
        figures: tab
            .report
            .as_deref()
            .map(|report| figures(report, state, zone, lang)),
        outcome: tab.outcome.as_ref().map(|text| text.text(lang).to_owned()),
        limits: tab.report.is_some().then(|| StorageLimitsView {
            max_file: field_view(&tab.max_file),
            total_quota: field_view(&tab.total_quota),
            member_quota: field_view(&tab.member_quota),
            save: storage(StorageIntent::SaveLimits),
        }),
        days: field_view(&tab.days),
        refresh: storage(StorageIntent::Refresh),
        older_than: storage(StorageIntent::Plan(CleanupChoice::OlderThan)),
    }
}

fn figures(
    report: &StorageReport,
    state: &ServerState,
    zone: TimeZoneChoice,
    lang: Lang,
) -> StorageFiguresView {
    StorageFiguresView {
        lines: lines(report, lang),
        channels: report
            .channels
            .iter()
            .map(|channel| StorageChannelView {
                id: channel.channel_id,
                name: channel_name(state, channel.channel_id),
                detail: StorageText::Channel {
                    messages: channel.messages,
                    files: channel.files,
                    bytes: channel.bytes,
                }
                .text(lang),
                empty: (channel.messages > 0).then(|| {
                    storage(StorageIntent::Plan(CleanupChoice::ChannelMessages(
                        channel.channel_id,
                    )))
                }),
                remove_files: (channel.files > 0).then(|| {
                    storage(StorageIntent::Plan(CleanupChoice::ChannelFiles(
                        channel.channel_id,
                    )))
                }),
            })
            .collect(),
        largest: report
            .largest
            .iter()
            .map(|file| StoredFileView {
                id: file.file_id,
                name: file.name.to_string(),
                size: file_size(file.size.get(), lang),
                detail: StorageText::StoredFile {
                    channel: channel_name(state, file.channel_id),
                    author: file.author_nickname.to_string(),
                    date: zone.format_in(file.created_at, lang),
                }
                .text(lang),
                remove: storage(StorageIntent::Plan(CleanupChoice::File(file.file_id))),
            })
            .collect(),
    }
}

/// Database, files, GIF library (already counted in the files), disk and
/// quotas (F255, F259).
fn lines(report: &StorageReport, lang: Lang) -> Vec<StorageLineView> {
    let line = |label: StorageLabel, value: String| StorageLineView {
        label: label.text(lang).to_owned(),
        value,
    };
    let limits = report.limits;
    vec![
        line(
            StorageLabel::Database,
            file_size(report.database_bytes, lang),
        ),
        line(StorageLabel::Files, file_size(report.files_bytes, lang)),
        line(
            StorageLabel::GifLibrary,
            format!(
                "{} ({})",
                file_size(report.gif_library_bytes, lang),
                StorageLabel::GifIncluded.text(lang)
            ),
        ),
        line(
            StorageLabel::Disk,
            StorageText::Disk {
                free: report.disk_free_bytes,
                total: report.disk_total_bytes,
            }
            .text(lang),
        ),
        line(
            StorageLabel::MaxFile,
            file_size(limits.max_file_bytes.get(), lang),
        ),
        line(
            StorageLabel::TotalQuota,
            StorageText::QuotaUse {
                used: report.files_bytes,
                quota: limits.total_quota_bytes.map(|quota| quota.get()),
            }
            .text(lang),
        ),
        line(
            StorageLabel::MemberQuota,
            StorageText::MemberQuota(limits.member_quota_bytes.map(|quota| quota.get())).text(lang),
        ),
    ]
}

/// Name of a channel; « ? » for one gone since.
fn channel_name(state: &ServerState, channel: ChannelId) -> String {
    state
        .channel(channel)
        .map_or_else(|| "?".to_owned(), |info| info.name.to_string())
}

/// Deletion shown before its confirmation, on any tab.
pub(super) fn removal(panel: &AdminPanel, state: &ServerState, lang: Lang) -> Option<RemovalView> {
    let Removing { removal, stage } = panel.storage.removing?;
    let view = match stage {
        Stage::Planning { .. } => RemovalView {
            text: StorageLabel::Planning.text(lang).to_owned(),
            confirm: None,
            cancel: true,
        },
        Stage::Applying(_) => RemovalView {
            text: StorageLabel::Applying.text(lang).to_owned(),
            confirm: None,
            cancel: false,
        },
        Stage::Shown(preview) => RemovalView {
            text: StorageText::Preview {
                removed: removed(removal, panel, state),
                count: preview.count,
                renewed: preview.renewed,
            }
            .text(lang),
            confirm: Some(storage(StorageIntent::Confirm)),
            cancel: true,
        },
    };
    Some(view)
}

/// What a deletion removes, named.
fn removed(removal: Removal, panel: &AdminPanel, state: &ServerState) -> Removed {
    match removal {
        Removal::Cleanup(CleanupAction::ChannelMessages { channel_id }) => {
            Removed::ChannelMessages(channel_name(state, channel_id))
        }
        Removal::Cleanup(CleanupAction::ChannelFiles { channel_id }) => {
            Removed::ChannelFiles(channel_name(state, channel_id))
        }
        Removal::Cleanup(CleanupAction::FilesOlderThan { days }) => Removed::OlderThan(days.get()),
        Removal::Cleanup(CleanupAction::File { file_id }) => Removed::File(
            panel
                .storage
                .report
                .as_ref()
                .and_then(|report| report.largest.iter().find(|file| file.file_id == file_id))
                .map_or_else(|| "?".to_owned(), |file| file.name.to_string()),
        ),
        Removal::Retention(draft) => Removed::Retention {
            channel: channel_name(state, draft.channel),
            files: draft.keep_files,
            messages: draft.keep_messages,
        },
    }
}

/// Retention choice open for a channel (F258).
pub(super) fn retention_editor(panel: &AdminPanel, lang: Lang) -> Option<RetentionEditView> {
    let draft = panel.storage.retention?;
    let options = |current: Retention, pick: fn(Retention) -> StorageIntent| {
        RETENTIONS
            .into_iter()
            .map(|retention| RetentionOptionView {
                label: StorageLabel::Retention(retention).text(lang).to_owned(),
                selected: retention == current,
                action: storage(pick(retention)),
            })
            .collect()
    };
    Some(RetentionEditView {
        channel: draft.channel,
        files: options(draft.keep_files, StorageIntent::KeepFiles),
        messages: options(draft.keep_messages, StorageIntent::KeepMessages),
        apply: storage(StorageIntent::ApplyRetention),
    })
}

/// Retention of a channel, on its button; highlighted when it is not
/// "forever".
pub(super) fn retention_setting(channel: &ChannelInfo, lang: Lang) -> RetentionOptionView {
    RetentionOptionView {
        label: StorageText::RetentionSetting {
            files: channel.keep_files,
            messages: channel.keep_messages,
        }
        .text(lang),
        selected: (channel.keep_files, channel.keep_messages)
            != (Retention::Forever, Retention::Forever),
        action: storage(StorageIntent::EditRetention(channel.id)),
    }
}

/// Alert banner (F260): only to an admin of the displayed server, while
/// the server says the storage is near its limit.
pub(super) fn alert(state: &ServerState, lang: Lang) -> Option<StorageAlertView> {
    let near = matches!(state.storage_alert(), StorageAlert::NearLimit(_));
    (near && state.role() == Role::Admin).then(|| StorageAlertView {
        text: StorageLabel::Alert.text(lang).to_owned(),
        link: StorageLabel::ViewStorage.text(lang).to_owned(),
        action: storage(StorageIntent::OpenFromAlert),
    })
}
