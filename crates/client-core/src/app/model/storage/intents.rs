//! Gestures of the "Storage" tab and of the retention choice: figures
//! read, deletion shown then confirmed, retention, limits (F255 to F260).

use disvoice_protocol::{
    ApplyCleanup, ChannelId, CleanupAction, ClientMessage, DeletionPolicy, FileRequest,
};

use super::super::super::command::{Asked, Command, Purpose};
use super::super::super::intent::{AdminIntent, AdminTab, CleanupChoice, StorageIntent};
use super::super::super::panels::Panel;
use super::super::super::panels::admin::AdminPanel;
use super::super::super::panels::storage::{
    Removal, Removing, RetentionDraft, Stage, parse_days, rule, shortens,
};
use super::super::super::states::ServerStates;
use super::super::AppModel;
use super::{PendingCleanup, StorageAsk, StorageState, admin_panel, preview, read};
use crate::i18n::StorageAction;

impl AppModel {
    pub(in super::super) fn storage_intent(
        &mut self,
        action: StorageIntent,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        // The banner's actions work without the admin menu open.
        if action == StorageIntent::OpenFromAlert {
            return self.open_storage_from_alert(states);
        }
        if action == StorageIntent::CloseAlert {
            return self.close_storage_alert(states);
        }
        let storage = &mut self.storage;
        let Some(panel) = admin_panel(&mut self.panel) else {
            return Vec::new();
        };
        panel.error = None;
        match action {
            StorageIntent::Open | StorageIntent::OpenFromAlert => show_tab(panel, storage),
            // Handled above, without the menu.
            StorageIntent::CloseAlert => Vec::new(),
            StorageIntent::Refresh => read(panel, storage),
            StorageIntent::Plan(choice) => plan(panel, storage, choice),
            StorageIntent::Confirm => confirm(panel, storage),
            StorageIntent::EditRetention(channel) => {
                edit_retention(panel, channel, states);
                Vec::new()
            }
            StorageIntent::KeepFiles(retention) => {
                pick_retention(panel, |draft| draft.keep_files = retention);
                Vec::new()
            }
            StorageIntent::KeepMessages(retention) => {
                pick_retention(panel, |draft| draft.keep_messages = retention);
                Vec::new()
            }
            StorageIntent::ApplyRetention => apply_retention(panel, storage, states),
            StorageIntent::SaveLimits => save_limits(panel, storage),
        }
    }

    /// "View storage" of the banner (F260): the admin menu of the
    /// displayed server, on its "Storage" tab.
    fn open_storage_from_alert(&mut self, states: &dyn ServerStates) -> Vec<Command> {
        let shown = self.selected();
        if !matches!(&self.panel, Some(Panel::Admin(panel)) if Some(panel.server) == shown) {
            self.close_panel();
            // Opening sends nothing.
            let _ = self.admin(AdminIntent::Open, states);
        }
        let storage = &mut self.storage;
        match admin_panel(&mut self.panel) {
            Some(panel) => show_tab(panel, storage),
            None => Vec::new(),
        }
    }
}

/// The "Storage" tab, its figures read again.
fn show_tab(panel: &mut AdminPanel, storage: &mut StorageState) -> Vec<Command> {
    panel.tab = AdminTab::Storage;
    panel.cancel();
    read(panel, storage)
}

/// Cleanup chosen: what it would remove is asked first (F256).
fn plan(panel: &mut AdminPanel, storage: &mut StorageState, choice: CleanupChoice) -> Vec<Command> {
    let action = match choice {
        CleanupChoice::ChannelMessages(channel_id) => CleanupAction::ChannelMessages { channel_id },
        CleanupChoice::ChannelFiles(channel_id) => CleanupAction::ChannelFiles { channel_id },
        CleanupChoice::File(file_id) => CleanupAction::File { file_id },
        CleanupChoice::OlderThan => match parse_days(panel.storage.days.text()) {
            Ok(days) => CleanupAction::FilesOlderThan { days },
            Err(label) => {
                panel.error = Some(rule(label));
                return Vec::new();
            }
        },
        CleanupChoice::DirectOlderThan => match parse_days(panel.storage.direct_days.text()) {
            Ok(days) => CleanupAction::DirectMessagesOlderThan { days },
            Err(label) => {
                panel.error = Some(rule(label));
                return Vec::new();
            }
        },
    };
    preview(panel, storage, Removal::Cleanup(action), None)
}

/// Confirmation of the deletion shown. A preview grown old, or outdated
/// by what happened since, is asked again instead; a renewed one whose
/// count changed is taken only once it could be read: nothing leaves
/// that was not shown.
fn confirm(panel: &mut AdminPanel, storage: &mut StorageState) -> Vec<Command> {
    let now = storage.clock.now();
    let Some(Removing {
        removal,
        stage: Stage::Shown(shown),
    }) = panel.storage.removing
    else {
        return Vec::new();
    };
    if shown.is_stale(now) {
        return preview(panel, storage, removal, Some(shown.count));
    }
    if !shown.accepts(now) {
        return Vec::new();
    }
    match removal {
        Removal::Cleanup(target) => {
            let asked = storage.next_ask();
            panel.storage.removing = Some(Removing {
                removal,
                stage: Stage::Applying(asked),
            });
            storage.cleanup = Some(PendingCleanup {
                server: panel.server,
                asked,
                target: target.into(),
            });
            let apply = ApplyCleanup {
                target,
                deletions: DeletionPolicy::Allow,
            };
            vec![Command::Ask {
                server: panel.server,
                message: ClientMessage::Files(FileRequest::ApplyCleanup(apply)),
                asked: Asked::Storage(StorageAsk::Cleanup(asked)),
            }]
        }
        Removal::Retention(draft) => {
            panel.storage.removing = None;
            vec![set_retention(panel, draft)]
        }
    }
}

/// Retention choice of a channel, from its current settings (F258).
fn edit_retention(panel: &mut AdminPanel, channel: ChannelId, states: &dyn ServerStates) {
    let Some(info) = states
        .state(panel.server)
        .and_then(|state| state.channel(channel))
    else {
        return;
    };
    panel.storage.drop_preview();
    panel.storage.retention = Some(RetentionDraft {
        channel,
        keep_files: info.keep_files,
        keep_messages: info.keep_messages,
    });
}

/// Another duration chosen: a retention preview shown no longer matches
/// the choice, it goes.
fn pick_retention(panel: &mut AdminPanel, pick: impl FnOnce(&mut RetentionDraft)) {
    let Some(draft) = panel.storage.retention.as_mut() else {
        return;
    };
    pick(draft);
    if matches!(
        panel.storage.removing,
        Some(Removing {
            removal: Removal::Retention(_),
            ..
        })
    ) {
        panel.storage.removing = None;
    }
}

/// Retention chosen: a shorter one shows first what it removes at once;
/// a longer one is applied right away. The choice stays open until the
/// server's layout shows it, so a refusal keeps it.
fn apply_retention(
    panel: &mut AdminPanel,
    storage: &mut StorageState,
    states: &dyn ServerStates,
) -> Vec<Command> {
    let Some(draft) = panel.storage.retention else {
        return Vec::new();
    };
    let Some(info) = states
        .state(panel.server)
        .and_then(|state| state.channel(draft.channel))
    else {
        panel.storage.retention = None;
        return Vec::new();
    };
    let current = (info.keep_files, info.keep_messages);
    if shortens(current.0, draft.keep_files) || shortens(current.1, draft.keep_messages) {
        return preview(panel, storage, Removal::Retention(draft), None);
    }
    if current == (draft.keep_files, draft.keep_messages) {
        panel.storage.retention = None;
        return Vec::new();
    }
    vec![set_retention(panel, draft)]
}

/// `set_channel_retention`.
fn set_retention(panel: &AdminPanel, draft: RetentionDraft) -> Command {
    Command::Request {
        server: panel.server,
        message: ClientMessage::Files(FileRequest::SetChannelRetention {
            channel_id: draft.channel,
            keep_files: draft.keep_files,
            keep_messages: draft.keep_messages,
        }),
        purpose: Purpose::Storage(StorageAction::Retention),
    }
}

/// `set_storage_limits` with the sizes and the alert threshold typed, then
/// the figures read again (F259, F267); a total quota set by the
/// environment goes back unchanged (F271). Nothing before the current
/// limits are read: an empty field would otherwise remove a quota the
/// admin never saw.
fn save_limits(panel: &mut AdminPanel, storage: &mut StorageState) -> Vec<Command> {
    let tab = &mut panel.storage;
    let Some(report) = tab.report.as_deref() else {
        return Vec::new();
    };
    let limits = match tab.typed_limits(report) {
        Ok(limits) => limits,
        Err(label) => {
            panel.error = Some(rule(label));
            return Vec::new();
        }
    };
    for field in [
        &mut tab.max_file,
        &mut tab.total_quota,
        &mut tab.member_quota,
        &mut tab.alert_percent,
    ] {
        field.accept();
    }
    let mut commands = vec![Command::Request {
        server: panel.server,
        message: ClientMessage::Files(FileRequest::SetStorageLimits(limits)),
        purpose: Purpose::Storage(StorageAction::Limits),
    }];
    commands.extend(read(panel, storage));
    commands
}
