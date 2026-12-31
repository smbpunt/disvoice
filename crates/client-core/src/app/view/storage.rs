//! Storage on screen (F255 to F260), computed from the admin menu and the
//! server state: figures of the tab, deletion shown, retention of a
//! channel, alert banner shown to admins only.

use disvoice_protocol::{
    ChannelId, ChannelInfo, CleanupAction, Retention, StorageReport, Timestamp,
};

use super::super::focus::TotalQuotaEntry;
use super::super::intent::{CleanupChoice, Intent, SelectId, StorageIntent};
use super::super::model::AppModel;
use super::super::panels::admin::AdminPanel;
use super::super::panels::storage::{RETENTIONS, Removal, Removing, Stage, StoragePanel};
use super::super::storage_alert::{AlertClosed, banner_shown};
use super::super::time::TimeZoneChoice;
use super::storage_types::{
    RemovalView, StorageAlertView, StorageChannelView, StorageFiguresView, StorageLimitsView,
    StorageLineView, StorageView, StoredFileView, TotalQuotaView,
};
use super::{SelectView, field_view};
use crate::i18n::{Lang, Removed, StorageLabel, StorageText, file_size};
use crate::state::ServerState;
use crate::state::rights::ServerRight;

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
        limits: tab.report.as_deref().map(|report| StorageLimitsView {
            max_file: field_view(&tab.max_file),
            total_quota: total_quota(tab, report, lang),
            member_quota: field_view(&tab.member_quota),
            alert_percent: field_view(&tab.alert_percent),
            save: storage(StorageIntent::SaveLimits),
        }),
        days: field_view(&tab.days),
        direct_days: field_view(&tab.direct_days),
        refresh: storage(StorageIntent::Refresh),
        older_than: storage(StorageIntent::Plan(CleanupChoice::OlderThan)),
        direct_older_than: storage(StorageIntent::Plan(CleanupChoice::DirectOlderThan)),
    }
}

/// Total quota: its field, or its value when the environment of the
/// server sets it (F271).
fn total_quota(tab: &StoragePanel, report: &StorageReport, lang: Lang) -> TotalQuotaView {
    match tab.total_quota_entry() {
        TotalQuotaEntry::Typed => TotalQuotaView::Typed(field_view(&tab.total_quota)),
        TotalQuotaEntry::Locked => TotalQuotaView::Locked {
            value: StorageText::Quota(report.limits.total_quota_bytes.map(|q| q.get())).text(lang),
            note: StorageLabel::QuotaLocked.text(lang).to_owned(),
        },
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

/// Database, files, GIF library, profile pictures and the picture of the
/// server, image of its theme (already counted in the files), direct
/// messages, disk and quotas (F255, F259, F365, F369, F512).
fn lines(report: &StorageReport, lang: Lang) -> Vec<StorageLineView> {
    let line = |(label, value): (StorageLabel, String)| StorageLineView {
        label: label.text(lang).to_owned(),
        value,
    };
    sizes(report, lang)
        .into_iter()
        .chain(limits(report, lang))
        .map(line)
        .collect()
}

/// What the server holds on its disk.
fn sizes(report: &StorageReport, lang: Lang) -> [(StorageLabel, String); 9] {
    [
        (
            StorageLabel::Database,
            file_size(report.database_bytes, lang),
        ),
        (StorageLabel::Files, file_size(report.files_bytes, lang)),
        (
            StorageLabel::GifLibrary,
            included(report.gif_library_bytes, StorageLabel::GifIncluded, lang),
        ),
        (
            StorageLabel::Photos,
            included(report.avatars_bytes, StorageLabel::PhotosIncluded, lang),
        ),
        (StorageLabel::ServerPhoto, server_photo(report, lang)),
        (StorageLabel::ServerTheme, server_theme(report, lang)),
        (
            StorageLabel::LinkPreviews,
            included(
                report.link_previews_bytes,
                StorageLabel::PreviewsIncluded,
                lang,
            ),
        ),
        (
            StorageLabel::DirectMessages,
            format!(
                "{} ({})",
                StorageText::Direct(report.direct_messages).text(lang),
                StorageLabel::DirectIncluded.text(lang)
            ),
        ),
        (
            StorageLabel::Disk,
            StorageText::Disk {
                free: report.disk_free_bytes,
                total: report.disk_total_bytes,
            }
            .text(lang),
        ),
    ]
}

/// The limits and what is used of them.
fn limits(report: &StorageReport, lang: Lang) -> [(StorageLabel, String); 3] {
    let limits = report.limits;
    [
        (
            StorageLabel::MaxFile,
            file_size(limits.max_file_bytes.get(), lang),
        ),
        (
            StorageLabel::TotalQuota,
            StorageText::QuotaUse {
                used: report.files_bytes,
                quota: limits.total_quota_bytes.map(|quota| quota.get()),
            }
            .text(lang),
        ),
        (
            StorageLabel::MemberQuota,
            StorageText::Quota(limits.member_quota_bytes.map(|quota| quota.get())).text(lang),
        ),
    ]
}

/// The picture of the server: « aucune » without one, otherwise its size
/// already counted in the files (F369).
fn server_photo(report: &StorageReport, lang: Lang) -> String {
    match report.server_photo_bytes {
        0 => StorageLabel::NoServerPhoto.text(lang).to_owned(),
        bytes => included(bytes, StorageLabel::ServerPhotoIncluded, lang),
    }
}

/// The background image of the theme of the server: « aucune image » for a
/// theme without image as without theme, since only the image weighs in the
/// files (F512).
fn server_theme(report: &StorageReport, lang: Lang) -> String {
    match report.server_theme_bytes {
        0 => StorageLabel::NoThemeImage.text(lang).to_owned(),
        bytes => included(bytes, StorageLabel::ServerThemeIncluded, lang),
    }
}

/// Weight of a part already counted in the files, said so.
fn included(bytes: u64, note: StorageLabel, lang: Lang) -> String {
    format!("{} ({})", file_size(bytes, lang), note.text(lang))
}

/// Name of a channel; « ? » for one gone since.
fn channel_name(state: &ServerState, channel: ChannelId) -> String {
    state
        .channel(channel)
        .map_or_else(|| "?".to_owned(), |info| info.name.to_string())
}

/// Cleanup shown before its confirmation, on any tab.
pub(super) fn cleanup_removal(
    panel: &AdminPanel,
    state: &ServerState,
    lang: Lang,
) -> Option<RemovalView> {
    let cleanup = panel.storage.retention_shown().is_none();
    cleanup.then(|| removal(panel, state, lang)).flatten()
}

/// What shorter durations of this channel would remove (F258).
pub(super) fn retention_removal(
    panel: &AdminPanel,
    state: &ServerState,
    channel: ChannelId,
    lang: Lang,
) -> Option<RemovalView> {
    let shown = panel.storage.retention_shown()?;
    (shown.channel == channel)
        .then(|| removal(panel, state, lang))
        .flatten()
}

fn removal(panel: &AdminPanel, state: &ServerState, lang: Lang) -> Option<RemovalView> {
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
        Removal::Cleanup(CleanupAction::DirectMessagesOlderThan { days }) => {
            Removed::DirectOlderThan(days.get())
        }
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

/// How long a channel keeps its files, then its messages (F258).
pub(super) fn durations(
    model: &AppModel,
    panel: &AdminPanel,
    channel: &ChannelInfo,
) -> (SelectView, SelectView) {
    let (id, lang) = (channel.id, model.lang());
    let kept = panel.storage.durations(channel);
    let choice = |what: &str, title: StorageLabel, current: Retention, keep: Keep| {
        model.select(
            SelectId::new(format!("channel-keep-{what}-{id}")),
            title.text(lang),
            &current,
            RETENTIONS,
            |value| StorageLabel::Retention(*value).text(lang).to_owned(),
            |value| storage(keep(id, value)),
        )
    };
    (
        choice(
            "files",
            StorageLabel::KeepFiles,
            kept.keep_files,
            StorageIntent::KeepFiles,
        ),
        choice(
            "messages",
            StorageLabel::KeepMessages,
            kept.keep_messages,
            StorageIntent::KeepMessages,
        ),
    )
}

/// The duration chosen for a channel, as an action.
type Keep = fn(ChannelId, Retention) -> StorageIntent;

/// Alert banner (F260): only to an admin of the displayed server, while
/// the server says the storage is near its limit and the admin did not
/// close it on this client in the last 7 days under the same threshold
/// (F267).
pub(super) fn alert(
    state: &ServerState,
    closed: Option<AlertClosed>,
    now: Timestamp,
    lang: Lang,
) -> Option<StorageAlertView> {
    let shown = banner_shown(state.storage_alert(), closed, now);
    (shown && state.may(ServerRight::Administer)).then(|| StorageAlertView {
        text: StorageLabel::Alert.text(lang).to_owned(),
        link: StorageLabel::ViewStorage.text(lang).to_owned(),
        action: storage(StorageIntent::OpenFromAlert),
        close: storage(StorageIntent::CloseAlert),
    })
}
