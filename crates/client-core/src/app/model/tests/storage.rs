//! Storage seen by an admin (F255): figures read, answers tied to their
//! request even across a reopened menu, refusals and unexpected answers
//! said. Helpers shared by the other storage tests.

use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::state::Role;
use disvoice_protocol::{
    ChannelStorage, CleanupAction, CleanupCount, CleanupReport, CleanupTarget, ClientMessage,
    DeletionPolicy, ErrorCode, FileRequest, MaxFileSize, QuotaBytes, RequestId, ServerMessage,
    StorageLimits, StorageReport, Timestamp,
};

use super::{DISCUSSION, Harness, channel};
use crate::app::clock::Clock;
use crate::app::command::{Asked, Command, Purpose};
use crate::app::intent::{AdminIntent, AdminTab, CleanupChoice, Intent, StorageIntent};
use crate::app::model::storage::StorageAsk;
use crate::app::view::{AdminView, ModalView, TotalQuotaView};
use crate::servers::{RequestError, ServerId};

pub(super) const A: ServerId = ServerId(1);
pub(super) const GIB: u64 = 1 << 30;

/// Clock stopped at an instant and a date; [`advance`] moves both.
#[derive(Debug)]
pub(super) struct TestClock {
    now: Instant,
    date: Timestamp,
}

impl TestClock {
    /// Clock stopped now, on a fixed date.
    pub(super) fn stopped() -> Self {
        Self {
            now: Instant::now(),
            date: Timestamp(1_800_000_000_000),
        }
    }
}

impl Clock for TestClock {
    fn now(&self) -> Instant {
        self.now
    }

    fn date(&self) -> Timestamp {
        self.date
    }
}

/// Moves the model's clock forward.
pub(super) fn advance(harness: &mut Harness, by: Duration) {
    let clock = &harness.model.storage.clock;
    let millis = i64::try_from(by.as_millis()).unwrap();
    harness.model.storage.clock = Arc::new(TestClock {
        now: clock.now() + by,
        date: Timestamp(clock.date().0 + millis),
    });
}

pub(super) fn storage(action: StorageIntent) -> Intent {
    Intent::Storage(action)
}

/// Admin of "Alpha", its menu open on the "Storage" tab, the clock
/// stopped; the number of the figures asked.
pub(super) fn storage_tab() -> (Harness, u64) {
    let mut harness = Harness::new();
    harness.model.storage.clock = Arc::new(TestClock::stopped());
    harness.connect(1, "Alpha", Role::Admin);
    harness.intent(Intent::Admin(AdminIntent::Open));
    let commands = harness.intent(Intent::Admin(AdminIntent::ShowTab(AdminTab::Storage)));
    (harness, figures_asked(&commands))
}

/// Number of the `fetch_storage` among the effects.
pub(super) fn figures_asked(commands: &[Command]) -> u64 {
    match asked(commands) {
        Some((ClientMessage::Files(FileRequest::FetchStorage), StorageAsk::Figures(n))) => n,
        other => panic!("figures expected, got {other:?}"),
    }
}

/// Storage tab with its figures read.
pub(super) fn read_tab() -> Harness {
    let (mut harness, number) = storage_tab();
    reply(&mut harness, StorageAsk::Figures(number), figures(GIB));
    harness
}

pub(super) fn asked(commands: &[Command]) -> Option<(ClientMessage, StorageAsk)> {
    commands.iter().find_map(|command| match command {
        Command::Ask {
            message,
            asked: Asked::Storage(ask),
            ..
        } => Some((message.clone(), *ask)),
        _ => None,
    })
}

pub(super) fn sent(commands: &[Command]) -> Option<ClientMessage> {
    commands.iter().find_map(|command| match command {
        Command::Request {
            message,
            purpose: Purpose::Storage(_) | Purpose::Retention(..),
            ..
        } => Some(message.clone()),
        _ => None,
    })
}

pub(super) fn panel(harness: &Harness) -> AdminView {
    match harness.view().modal {
        Some(ModalView::Admin(view)) => *view,
        other => panic!("admin menu expected, got {other:?}"),
    }
}

pub(super) fn figures(files_bytes: u64) -> ServerMessage {
    ServerMessage::Storage(StorageReport {
        request_id: RequestId(9),
        database_bytes: 12 << 20,
        files_bytes,
        gif_library_bytes: 3 << 20,
        avatars_bytes: 2 << 20,
        server_photo_bytes: 150 << 10,
        server_theme_bytes: 700 << 10,
        link_previews_bytes: 512 << 10,
        direct_messages: disvoice_protocol::DirectStorage {
            conversations: 12,
            messages: 1240,
            files: 85,
            bytes: 310 << 20,
        },
        disk_free_bytes: 100 * GIB,
        disk_total_bytes: 500 * GIB,
        limits: StorageLimits {
            max_file_bytes: MaxFileSize::new(10 << 20).unwrap(),
            total_quota_bytes: Some(QuotaBytes::new(10 * GIB).unwrap()),
            member_quota_bytes: None,
            alert_percent: disvoice_protocol::AlertPercent::new(90).unwrap(),
        },
        total_quota_source: disvoice_protocol::QuotaSource::Settings,
        channels: vec![ChannelStorage {
            channel_id: channel(DISCUSSION),
            messages: 1240,
            files: 312,
            bytes: 1_503_238_554,
        }],
        largest: Vec::new(),
    })
}

pub(super) fn plan(target: CleanupTarget, files: u64) -> ServerMessage {
    ServerMessage::CleanupPlan(CleanupReport {
        request_id: RequestId(10),
        target,
        count: CleanupCount {
            messages: 0,
            files,
            bytes: 1_503_238_554,
        },
    })
}

pub(super) fn reply(harness: &mut Harness, ask: StorageAsk, answer: ServerMessage) -> Vec<Command> {
    harness
        .model
        .reply_arrived(A, (Asked::Storage(ask), Ok(answer)), &harness.states)
}

pub(super) fn refuse(harness: &mut Harness, ask: StorageAsk, error: RequestError) -> Vec<Command> {
    harness
        .model
        .reply_arrived(A, (Asked::Storage(ask), Err(error)), &harness.states)
}

/// Asks what emptying the files of "discussion" removes; the number of
/// the preview asked.
pub(super) fn preview_files(harness: &mut Harness) -> u64 {
    let commands = harness.intent(storage(StorageIntent::Plan(CleanupChoice::ChannelFiles(
        channel(DISCUSSION),
    ))));
    match asked(&commands) {
        Some((ClientMessage::Files(FileRequest::PlanCleanup { .. }), StorageAsk::Preview(n))) => n,
        other => panic!("preview expected, got {other:?}"),
    }
}

/// The files of "discussion" shown: `files` would leave.
pub(super) fn show_files(harness: &mut Harness, files: u64) {
    let number = preview_files(harness);
    reply(
        harness,
        StorageAsk::Preview(number),
        plan(files_target(), files),
    );
}

pub(super) fn files_target() -> CleanupTarget {
    CleanupTarget::ChannelFiles {
        channel_id: channel(DISCUSSION),
    }
}

/// Number of the `apply_cleanup` of the files of "discussion", with
/// deletions allowed.
pub(super) fn applied_files(commands: &[Command]) -> u64 {
    let Some((ClientMessage::Files(FileRequest::ApplyCleanup(apply)), StorageAsk::Cleanup(n))) =
        asked(commands)
    else {
        panic!("cleanup expected, got {commands:?}");
    };
    let channel_id = channel(DISCUSSION);
    assert_eq!(apply.target, CleanupAction::ChannelFiles { channel_id });
    assert_eq!(apply.deletions, DeletionPolicy::Allow);
    n
}

/// F255: the figures read are shown, the GIF library apart, the quota
/// used; the limits are written back in their fields.
#[test]
fn figures_are_shown_with_the_limits() {
    let (mut harness, number) = storage_tab();
    let view = panel(&harness).storage.unwrap();
    assert!(view.reading && view.limits.is_none());
    reply(&mut harness, StorageAsk::Figures(number), figures(GIB));
    let view = panel(&harness).storage.unwrap();
    assert!(!view.reading);
    let values: Vec<_> = view
        .figures
        .as_ref()
        .unwrap()
        .lines
        .iter()
        .map(|line| line.value.clone())
        .collect();
    assert_eq!(
        values,
        [
            "12 Mo",
            "1 Go",
            "3 Mo (déjà comptée dans les fichiers)",
            "2 Mo (déjà comptées dans les fichiers)",
            "150 Ko (déjà comptée dans les fichiers)",
            "700 Ko (déjà compté dans les fichiers, hors quota des membres)",
            "512 Ko (déjà comptés dans les fichiers, hors quota des membres)",
            "12 conversations · 1\u{202f}240 messages · 85 fichiers · 310 Mo (déjà comptés dans les fichiers)",
            "100 Go libres sur 500 Go",
            "10 Mo",
            "1 Go utilisés sur 10 Go (10 %)",
            "aucun"
        ]
    );
    assert_eq!(
        view.figures.unwrap().channels[0].detail,
        "1\u{202f}240 messages · 312 fichiers · 1,4 Go"
    );
    let limits = view.limits.unwrap();
    assert_eq!(limits.max_file.text, "10 Mo");
    assert!(matches!(limits.total_quota, TotalQuotaView::Typed(field) if field.text == "10 Go"));
    assert_eq!(limits.member_quota.text, "");
    assert_eq!(limits.alert_percent.text, "90");
}

/// Each answer is tied to its request: an older `storage`, an answer of
/// another server or of another preview changes nothing.
#[test]
fn answers_are_tied_to_their_request() {
    let (mut harness, first) = storage_tab();
    let second = figures_asked(&harness.intent(storage(StorageIntent::Refresh)));
    reply(&mut harness, StorageAsk::Figures(first), figures(GIB));
    assert!(panel(&harness).storage.unwrap().figures.is_none());
    let other_server = harness.model.reply_arrived(
        ServerId(2),
        (
            Asked::Storage(StorageAsk::Figures(second)),
            Ok(figures(GIB)),
        ),
        &harness.states,
    );
    assert!(other_server.is_empty());
    assert!(panel(&harness).storage.unwrap().figures.is_none());
    reply(&mut harness, StorageAsk::Figures(second), figures(GIB));
    assert!(panel(&harness).storage.unwrap().figures.is_some());

    let number = preview_files(&mut harness);
    reply(
        &mut harness,
        StorageAsk::Preview(number + 7),
        plan(files_target(), 312),
    );
    assert_eq!(panel(&harness).removal.unwrap().confirm, None);
    reply(
        &mut harness,
        StorageAsk::Preview(number),
        plan(files_target(), 312),
    );
    assert!(panel(&harness).removal.unwrap().confirm.is_some());
}

/// Numbers are never reused: the answer to a request of a menu closed
/// since is not taken for one of the reopened menu.
#[test]
fn a_reopened_menu_ignores_older_answers() {
    let (mut harness, old) = storage_tab();
    harness.intent(Intent::Cancel);
    assert_eq!(harness.view().modal, None);
    assert!(reply(&mut harness, StorageAsk::Figures(old), figures(GIB)).is_empty());
    harness.intent(Intent::Admin(AdminIntent::Open));
    let new =
        figures_asked(&harness.intent(Intent::Admin(AdminIntent::ShowTab(AdminTab::Storage))));
    assert_ne!(old, new);
    reply(&mut harness, StorageAsk::Figures(old), figures(GIB));
    assert!(panel(&harness).storage.unwrap().figures.is_none());
    reply(&mut harness, StorageAsk::Figures(new), figures(GIB));
    assert!(panel(&harness).storage.unwrap().figures.is_some());
}

/// F256: a refused preview, or an answer of another kind or target, ends
/// the wait and is said in the menu.
#[test]
fn a_refused_or_unexpected_preview_is_said() {
    let mut harness = read_tab();
    let number = preview_files(&mut harness);
    refuse(
        &mut harness,
        StorageAsk::Preview(number),
        RequestError::Rejected(ErrorCode::Forbidden),
    );
    let view = panel(&harness);
    assert_eq!(view.removal, None);
    assert!(view.error.unwrap().starts_with("Aperçu impossible"));

    let number = preview_files(&mut harness);
    let other = CleanupTarget::ChannelMessages {
        channel_id: channel(DISCUSSION),
    };
    reply(&mut harness, StorageAsk::Preview(number), plan(other, 3));
    let view = panel(&harness);
    assert_eq!(view.removal, None);
    assert_eq!(
        view.error.as_deref(),
        Some("Aperçu impossible : réponse inattendue du serveur")
    );
}
