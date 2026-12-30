//! Answers of the storage requests: figures read, preview shown, what a
//! cleanup really removed (`cleanup_applied`), or the refusal said. An
//! answer to a request no longer awaited is dropped; the result of a
//! cleanup sent is always said, in the admin menu or else in the notice
//! bar, and the figures are read again.
//!
//! The answers are matched on the one `ServerMessage` variant awaited:
//! listing the seventy others in each `match` would hide the rule, and any
//! other answer is handled the same way (unexpected).

use disvoice_protocol::{CleanupTarget, ServerMessage};

use super::super::super::command::Command;
use super::super::super::field_text::Revisions;
use super::super::super::panels::Panel;
use super::super::super::panels::admin::AdminPanel;
use super::super::super::panels::storage::{Preview, Removing, RetentionDraft, Stage};
use super::super::super::time::TimeZoneChoice;
use super::super::AppModel;
use super::{StorageAsk, admin_panel, read};
use crate::i18n::{ConnectionText, Lang, Notice, StorageAction, StorageLabel, StorageText};
use crate::servers::{RequestError, ServerId};

type Answer = Result<ServerMessage, RequestError>;

impl AppModel {
    /// Answer of `fetch_storage`, `plan_cleanup` or `apply_cleanup`.
    pub(crate) fn storage_reply(
        &mut self,
        server: ServerId,
        ask: StorageAsk,
        result: Answer,
    ) -> Vec<Command> {
        let (zone, lang) = (self.zone, self.lang());
        let now = self.storage.clock.now();
        if let StorageAsk::Cleanup(asked) = ask {
            return self.cleanup_answered(server, asked, result);
        }
        let revisions = &mut self.revisions;
        let Some(panel) = admin_panel(&mut self.panel).filter(|panel| panel.server == server)
        else {
            return Vec::new();
        };
        let failed = match ask {
            StorageAsk::Figures(asked) => figures(panel, asked, result, (revisions, lang), zone),
            StorageAsk::Preview(asked) => previewed(panel, asked, result, now, zone),
            StorageAsk::Cleanup(_) => None,
        };
        if let Some(text) = failed {
            panel.error = Some(text.text);
        }
        Vec::new()
    }

    /// Refusal of a storage request sent without awaiting its answer
    /// (limits): said in the admin menu of its server, else in the notice
    /// bar.
    pub(crate) fn storage_failed(
        &mut self,
        server: ServerId,
        action: StorageAction,
        error: &RequestError,
    ) {
        let text = failure(action, error, self.zone);
        match self.panel.as_mut() {
            Some(Panel::Admin(panel)) if panel.server == server => {
                panel.error = Some(text.text);
            }
            Some(_) | None => self.tell(text),
        }
    }

    /// Refused durations (F258): those of the server are shown again.
    pub(crate) fn retention_failed(
        &mut self,
        server: ServerId,
        sent: RetentionDraft,
        error: &RequestError,
    ) {
        if let Some(panel) = admin_panel(&mut self.panel)
            && panel.server == server
        {
            panel.storage.retention_refused(sent);
        }
        self.storage_failed(server, StorageAction::Retention, error);
    }

    /// `cleanup_applied`, a refusal or a cut: what happened is said, in
    /// the admin menu of the server if open, else in the notice bar, and
    /// the figures are read again.
    fn cleanup_answered(&mut self, server: ServerId, asked: u64, result: Answer) -> Vec<Command> {
        let Some(pending) = self
            .storage
            .cleanup
            .filter(|pending| (pending.server, pending.asked) == (server, asked))
        else {
            return Vec::new();
        };
        self.storage.cleanup = None;
        let text = cleanup_outcome(pending.target, result, self.zone);
        let storage = &mut self.storage;
        let Some(panel) = admin_panel(&mut self.panel).filter(|panel| panel.server == server)
        else {
            self.tell(text);
            return Vec::new();
        };
        if panel.storage.applying() {
            panel.storage.removing = None;
        }
        panel.storage.outcome = Some(text.text);
        read(panel, storage)
    }
}

/// `storage`: the figures of the tab (F255); the refusal to say, if any.
fn figures(
    panel: &mut AdminPanel,
    asked: u64,
    result: Answer,
    (revisions, lang): (&mut Revisions, Lang),
    zone: TimeZoneChoice,
) -> Option<Notice> {
    let storage = &mut panel.storage;
    if storage.reading != Some(asked) {
        return None;
    }
    storage.reading = None;
    match result {
        Ok(ServerMessage::Storage(report)) => {
            storage.read(report, revisions, lang);
            None
        }
        Ok(_) => Some(unexpected(StorageAction::Read)),
        // Read again once connected (F579).
        Err(RequestError::Interrupted | RequestError::NotConnected) => None,
        Err(error) => Some(failure(StorageAction::Read, &error, zone)),
    }
}

/// `cleanup_plan`: what the deletion awaited would remove, shown; any
/// other answer ends the wait with its reason.
fn previewed(
    panel: &mut AdminPanel,
    asked: u64,
    result: Answer,
    now: std::time::Instant,
    zone: TimeZoneChoice,
) -> Option<Notice> {
    let storage = &mut panel.storage;
    let Some(Removing {
        removal,
        stage: Stage::Planning {
            asked: awaited,
            previous,
        },
    }) = storage.removing
    else {
        return None;
    };
    if awaited != asked {
        return None;
    }
    storage.removing = None;
    match result {
        Ok(ServerMessage::CleanupPlan(plan)) if plan.target == removal.target() => {
            storage.removing = Some(Removing {
                removal,
                stage: Stage::Shown(Preview::new(plan.count, now, previous)),
            });
            None
        }
        Ok(_) => Some(unexpected(StorageAction::Preview)),
        Err(error) => Some(failure(StorageAction::Preview, &error, zone)),
    }
}

/// What a cleanup sent led to: what really left, a refusal, or a result
/// unknown (cut, or an answer that does not match the request).
fn cleanup_outcome(target: CleanupTarget, result: Answer, zone: TimeZoneChoice) -> Notice {
    match result {
        Ok(ServerMessage::CleanupApplied(applied)) if applied.target == target => {
            Notice::new(|_| StorageText::Outcome(applied.count))
        }
        Ok(_) => Notice::new(|lang| {
            let reason = StorageLabel::Unexpected.text(lang).to_owned();
            StorageText::Unknown { reason }
        }),
        Err(error @ RequestError::Interrupted) => Notice::new(|lang| {
            let reason = ConnectionText::Request(error.clone(), zone).text(lang);
            StorageText::Unknown { reason }
        }),
        Err(error) => failure(StorageAction::Cleanup, &error, zone),
    }
}

/// Refusal of a storage request, in both languages.
fn failure(action: StorageAction, error: &RequestError, zone: TimeZoneChoice) -> Notice {
    Notice::new(|lang| {
        let reason = ConnectionText::Request(error.clone(), zone).text(lang);
        StorageText::Failed { action, reason }
    })
}

/// Answer of another kind than the one awaited.
fn unexpected(action: StorageAction) -> Notice {
    Notice::new(|lang| {
        let reason = StorageLabel::Unexpected.text(lang).to_owned();
        StorageText::Failed { action, reason }
    })
}
