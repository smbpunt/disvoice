//! Storage of a server, seen and cleaned by an admin (F255 to F260): the
//! tab's figures, cleanups and shorter retentions shown before they are
//! confirmed, quotas. Every deletion is shown first; a cleanup sent is
//! never cancelled and its result is always said. The server remains the
//! sole judge of rights, quotas and what really leaves.

mod alert;
mod events;
mod intents;
mod replies;

use std::sync::Arc;

use disvoice_protocol::{CleanupCount, CleanupTarget, ClientMessage, FileRequest};

use super::super::clock::{Clock, SystemClock};
use super::super::command::{Asked, Command};
use super::super::panels::Panel;
use super::super::panels::admin::AdminPanel;
use super::super::panels::storage::{Removal, Removing, Stage};
use crate::servers::ServerId;

/// What a storage request is for, under the number the model gave it: an
/// answer to an older request is dropped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StorageAsk {
    /// `fetch_storage`.
    Figures(u64),
    /// `plan_cleanup`.
    Preview(u64),
    /// `apply_cleanup`.
    Cleanup(u64),
}

/// `apply_cleanup` sent, awaited even if the admin menu closes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PendingCleanup {
    pub(crate) server: ServerId,
    pub(crate) asked: u64,
    pub(crate) target: CleanupTarget,
}

/// Storage state kept by the model across admin menus: request numbers
/// never reused, cleanup awaited, clock of the previews' age.
#[derive(Debug, Clone)]
pub(crate) struct StorageState {
    asked: u64,
    pub(crate) cleanup: Option<PendingCleanup>,
    pub(crate) clock: Arc<dyn Clock>,
}

impl Default for StorageState {
    fn default() -> Self {
        Self {
            asked: 0,
            cleanup: None,
            clock: Arc::new(SystemClock),
        }
    }
}

impl StorageState {
    /// Number of the next request.
    pub(crate) fn next_ask(&mut self) -> u64 {
        self.asked += 1;
        self.asked
    }
}

/// The open admin menu.
fn admin_panel(panel: &mut Option<Panel>) -> Option<&mut AdminPanel> {
    match panel.as_mut() {
        Some(Panel::Admin(panel)) => Some(panel),
        Some(_) | None => None,
    }
}

/// `fetch_storage`: the figures are read again (F255).
pub(super) fn read(panel: &mut AdminPanel, storage: &mut StorageState) -> Vec<Command> {
    let asked = storage.next_ask();
    panel.storage.reading = Some(asked);
    vec![Command::Ask {
        server: panel.server,
        message: ClientMessage::Files(FileRequest::FetchStorage),
        asked: Asked::Storage(StorageAsk::Figures(asked)),
    }]
}

/// `plan_cleanup` of a deletion, shown before any confirmation; nothing
/// while a cleanup sent awaits its result. `previous`: what the preview
/// it replaces said.
fn preview(
    panel: &mut AdminPanel,
    storage: &mut StorageState,
    removal: Removal,
    previous: Option<CleanupCount>,
) -> Vec<Command> {
    if panel.storage.applying() {
        return Vec::new();
    }
    let asked = storage.next_ask();
    panel.storage.outcome = None;
    panel.storage.removing = Some(Removing {
        removal,
        stage: Stage::Planning { asked, previous },
    });
    let target = removal.target();
    vec![Command::Ask {
        server: panel.server,
        message: ClientMessage::Files(FileRequest::PlanCleanup { target }),
        asked: Asked::Storage(StorageAsk::Preview(asked)),
    }]
}
