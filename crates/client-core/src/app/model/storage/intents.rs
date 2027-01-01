//! Gestures of the "Storage" tab and of the retention choice: figures
//! read, deletion shown then confirmed, retention, limits (F255 to F260).

use disvoice_protocol::{
    ApplyCleanup, ChannelId, CleanupAction, ClientMessage, DeletionPolicy, ErrorCode, FileRequest,
    ImpactId, ImpactKind, Kept, SettingValue, SettingsRequest, SettingsScope,
};

use super::super::super::command::{Asked, Command, Purpose};
use super::super::super::intent::{AdminIntent, AdminTab, CleanupChoice, StorageIntent};
use super::super::super::panels::Panel;
use super::super::super::panels::admin::AdminPanel;
use super::super::super::panels::storage::{
    Removal, Removing, RetentionDraft, RetentionStep, Stage, parse_days, rule,
};
use super::super::super::states::ServerStates;
use super::super::AppModel;
use super::{PendingCleanup, StorageAsk, StorageState, admin_panel, preview, read};
use crate::i18n::{StorageAction, StorageLabel};
use crate::servers::{RequestError, ServerId};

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
            // Handled above, without the page.
            StorageIntent::OpenFromAlert | StorageIntent::CloseAlert => Vec::new(),
            StorageIntent::Refresh => read(panel, storage),
            StorageIntent::Plan(choice) => plan(panel, storage, choice),
            StorageIntent::Confirm => confirm(panel, storage, states),
            StorageIntent::GiveUp => {
                panel.storage.drop_preview();
                Vec::new()
            }
            StorageIntent::KeepFiles(channel, kept) => keep(
                panel,
                storage,
                states,
                (channel, |draft| draft.keep_files = kept),
            ),
            StorageIntent::KeepMessages(channel, kept) => keep(
                panel,
                storage,
                states,
                (channel, |draft| draft.keep_messages = kept),
            ),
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
        self.show_admin_tab(AdminTab::Storage, states)
    }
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
fn confirm(
    panel: &mut AdminPanel,
    storage: &mut StorageState,
    states: &dyn ServerStates,
) -> Vec<Command> {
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
            let sent = set_retention(panel, states, (draft, RetentionStep::Confirmed));
            panel.storage.retention_confirmed = (!sent.is_empty()).then_some(draft);
            sent
        }
    }
}

/// One duration chosen for a channel (F258): applied at once, unless it is
/// shorter, which shows first what it removes. The other one stays as the
/// server has it. What was shown no longer matches the choice, it goes.
fn keep(
    panel: &mut AdminPanel,
    storage: &mut StorageState,
    states: &dyn ServerStates,
    (channel, pick): (ChannelId, impl FnOnce(&mut RetentionDraft)),
) -> Vec<Command> {
    panel.storage.drop_retention_preview();
    let state = states.state(panel.server);
    let Some(info) = state.and_then(|state| state.channel(channel)) else {
        return Vec::new();
    };
    let current = panel.storage.durations(info);
    let mut chosen = current;
    pick(&mut chosen);
    if chosen == current {
        return Vec::new();
    }
    if panel.storage.is_shortening(channel) {
        panel.error = Some(rule(StorageLabel::CleanupRunning));
        return Vec::new();
    }
    if current.is_shortened_by(chosen) {
        if panel.storage.applying() {
            panel.error = Some(rule(StorageLabel::CleanupRunning));
            return Vec::new();
        }
        return preview(panel, storage, Removal::Retention(chosen), None);
    }
    set_retention(panel, states, (chosen, RetentionStep::Chosen))
}

/// `set_setting` for the duration that changes; the choice is kept until the
/// layout shows it.
fn set_retention(
    panel: &mut AdminPanel,
    states: &dyn ServerStates,
    (draft, step): (RetentionDraft, RetentionStep),
) -> Vec<Command> {
    let server = panel.server;
    let state = states.state(server);
    let Some(info) = state.and_then(|state| state.channel(draft.channel)) else {
        return Vec::new();
    };
    let values = panel.storage.durations(info).changed_to(draft);
    panel.storage.await_retention(draft);
    let sent = values.map(|value| duration(server, (draft, step), value, None));
    sent.collect()
}

fn duration(
    server: ServerId,
    (draft, step): (RetentionDraft, RetentionStep),
    value: SettingValue,
    confirmed: Option<ImpactId>,
) -> Command {
    let scope = SettingsScope::Channel {
        channel_id: draft.channel,
    };
    let request = SettingsRequest::SetSetting {
        scope,
        value,
        confirmed,
    };
    Command::Request {
        server,
        message: ClientMessage::Settings(request),
        purpose: Purpose::Retention(draft, step),
    }
}

impl AppModel {
    /// The durations sent are applied, agreed to, or refused (F258, F614).
    pub(in crate::app::model) fn retention_answered(
        &mut self,
        server: ServerId,
        (sent, step): (RetentionDraft, RetentionStep),
        result: Result<(), RequestError>,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let panel = admin_panel(&mut self.panel).filter(|panel| panel.server == server);
        let mut tab = panel.map(|panel| &mut panel.storage);
        let replaced = tab.as_ref().is_some_and(|tab| tab.has_replaced(sent));
        if let Err(error) = &result
            && !replaced
            && let Some(agreed) = retention_agreed(server, (sent, step), error)
        {
            return vec![agreed];
        }
        if let Some(tab) = tab.as_mut() {
            tab.retention_settled(sent);
        }
        match result {
            Ok(()) => Vec::new(),
            Err(error) => {
                let refused = Purpose::Retention(sent, step);
                self.request_refused(server, refused, &error, states)
            }
        }
    }
}

/// The durations that were shown and confirmed, sent again with the agreement
/// that the server asks for (F614). `None` if it would do anything else than
/// what was shown, or if it asks a second time: that is a refusal.
fn retention_agreed(
    server: ServerId,
    (draft, step): (RetentionDraft, RetentionStep),
    error: &RequestError,
) -> Option<Command> {
    let RequestError::Rejected(ErrorCode::ConfirmationRequired { impact }) = error else {
        return None;
    };
    let ImpactKind::Channels {
        opened, shortened, ..
    } = &impact.kind
    else {
        return None;
    };
    let [change] = shortened.channels.as_slice() else {
        return None;
    };
    let durations = |kept: Kept| RetentionDraft {
        channel: change.channel_id,
        keep_files: kept.keep_files,
        keep_messages: kept.keep_messages,
    };
    let shown = opened.total == 0 && shortened.total == 1 && durations(change.after) == draft;
    if step != RetentionStep::Confirmed || !shown {
        return None;
    }
    // One of the two at a time: the other is that of the server.
    let value = durations(change.before).changed_to(draft).next()?;
    let agreed = (draft, RetentionStep::Agreed);
    Some(duration(server, agreed, value, Some(impact.id)))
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
