//! Cleanups seen by an admin (F256): shown then confirmed, cancelled
//! before being sent; once sent, never cancelled nor replaced, its result
//! always said (what left, refused, unknown) and the figures read again.

use disvoice_protocol::{
    CleanupCount, CleanupReport, CleanupTarget, ErrorCode, RequestId, ServerMessage,
};

use super::storage::{
    applied_files, asked, files_target, panel, preview_files, read_tab, refuse, reply, show_files,
    storage,
};
use super::{DISCUSSION, Harness, channel};
use crate::app::command::Command;
use crate::app::intent::{AdminIntent, AdminTab, CleanupChoice, Intent, StorageIntent};
use crate::app::model::storage::StorageAsk;
use crate::i18n::{Lang, StorageLabel};
use crate::servers::RequestError;

fn applied(target: CleanupTarget) -> ServerMessage {
    ServerMessage::CleanupApplied(CleanupReport {
        request_id: RequestId(11),
        target,
        count: CleanupCount {
            messages: 1,
            files: 310,
            bytes: 4096,
        },
    })
}

/// Files of "discussion" shown then confirmed: the number of the cleanup.
fn applying(harness: &mut Harness) -> u64 {
    show_files(harness, 312);
    applied_files(&harness.intent(storage(StorageIntent::Confirm)))
}

fn figures_read(commands: &[Command]) -> bool {
    matches!(asked(commands), Some((_, StorageAsk::Figures(_))))
}

fn outcome(harness: &Harness) -> Option<String> {
    panel(harness).storage.and_then(|tab| tab.outcome)
}

const DONE: &str = "Supprimé : 1 message, 310 fichiers, 4 Ko.";

/// F256: nothing leaves before its preview is shown and confirmed; what
/// really left (`cleanup_applied`) is said, the figures read again.
#[test]
fn a_cleanup_is_shown_then_confirmed() {
    let mut harness = read_tab();
    assert!(harness.intent(storage(StorageIntent::Confirm)).is_empty());
    let number = preview_files(&mut harness);
    let removal = panel(&harness).removal.unwrap();
    assert_eq!(removal.text, StorageLabel::Planning.text(Lang::Fr));
    assert!(removal.cancel && removal.confirm.is_none());
    assert!(harness.intent(storage(StorageIntent::Confirm)).is_empty());
    reply(
        &mut harness,
        StorageAsk::Preview(number),
        super::storage::plan(files_target(), 312),
    );
    let removal = panel(&harness).removal.unwrap();
    assert_eq!(
        removal.text,
        "Supprimer les fichiers de #discussion : 312 fichiers, 1,4 Go. Les messages avec du texte restent."
    );
    let n = applied_files(&harness.intent(removal.confirm.unwrap()));
    let removal = panel(&harness).removal.unwrap();
    assert!(!removal.cancel && removal.confirm.is_none());
    let commands = reply(
        &mut harness,
        StorageAsk::Cleanup(n),
        applied(files_target()),
    );
    assert!(figures_read(&commands));
    assert_eq!(panel(&harness).removal, None);
    assert_eq!(outcome(&harness).as_deref(), Some(DONE));
}

/// Escape drops the preview: nothing is sent, the menu stays open.
#[test]
fn a_cancelled_cleanup_sends_nothing() {
    let mut harness = read_tab();
    show_files(&mut harness, 3);
    assert!(harness.intent(Intent::Cancel).is_empty());
    assert_eq!(panel(&harness).removal, None);
    assert!(harness.intent(storage(StorageIntent::Confirm)).is_empty());
}

/// A cleanup sent cannot be cancelled nor replaced: another tab,
/// the tab opened again, another cleanup leave it awaited, and its result
/// is said once back on the tab.
#[test]
fn a_cleanup_sent_is_never_cancelled() {
    let mut harness = read_tab();
    let n = applying(&mut harness);
    harness.intent(Intent::Admin(AdminIntent::ShowTab(AdminTab::Channels)));
    assert!(panel(&harness).removal.is_some());
    harness.intent(Intent::Admin(AdminIntent::ShowTab(AdminTab::Storage)));
    let other = storage(StorageIntent::Plan(CleanupChoice::ChannelMessages(
        channel(DISCUSSION),
    )));
    assert_eq!(asked(&harness.intent(other)), None);
    let removal = panel(&harness).removal.unwrap();
    assert_eq!(removal.text, StorageLabel::Applying.text(Lang::Fr));
    let commands = reply(
        &mut harness,
        StorageAsk::Cleanup(n),
        applied(files_target()),
    );
    assert!(figures_read(&commands));
    assert_eq!(outcome(&harness).as_deref(), Some(DONE));
}

/// A second "Confirm" while the cleanup is sent sends nothing more.
#[test]
fn a_second_confirm_while_applying_sends_nothing() {
    let mut harness = read_tab();
    applying(&mut harness);
    assert!(harness.intent(storage(StorageIntent::Confirm)).is_empty());
}

/// Escape while the cleanup is sent closes the menu without cancelling
/// anything: its result is said in the notice bar.
#[test]
fn a_cleanup_result_reaches_a_closed_menu() {
    let mut harness = read_tab();
    let n = applying(&mut harness);
    // Escape: nothing to cancel, the menu closes.
    harness.intent(Intent::Cancel);
    assert_eq!(harness.view().modal, None);
    reply(
        &mut harness,
        StorageAsk::Cleanup(n),
        applied(files_target()),
    );
    assert_eq!(harness.view().said(), Some(DONE));
}

/// A refused cleanup is said as refused, a cut one as unknown; the
/// figures are read again each time.
#[test]
fn a_refused_or_cut_cleanup_is_said() {
    let mut harness = read_tab();
    let n = applying(&mut harness);
    let refused = RequestError::Rejected(ErrorCode::Forbidden);
    assert!(figures_read(&refuse(
        &mut harness,
        StorageAsk::Cleanup(n),
        refused
    )));
    assert!(
        outcome(&harness)
            .unwrap()
            .starts_with("Nettoyage impossible")
    );
    assert_eq!(panel(&harness).removal, None);

    let n = applying(&mut harness);
    let commands = refuse(
        &mut harness,
        StorageAsk::Cleanup(n),
        RequestError::Interrupted,
    );
    assert!(figures_read(&commands));
    assert!(
        outcome(&harness)
            .unwrap()
            .starts_with("Résultat de la suppression inconnu")
    );
}

/// An answer for another target is said as unknown and the figures read
/// again; one for another number or server changes nothing.
#[test]
fn an_unmatched_cleanup_answer_is_said_or_dropped() {
    let mut harness = read_tab();
    let n = applying(&mut harness);
    let elsewhere = CleanupTarget::ChannelMessages {
        channel_id: channel(DISCUSSION),
    };
    assert!(figures_read(&reply(
        &mut harness,
        StorageAsk::Cleanup(n),
        applied(elsewhere)
    )));
    assert_eq!(
        outcome(&harness).as_deref(),
        Some(
            "Résultat de la suppression inconnu : réponse inattendue du serveur. Les chiffres sont relus."
        )
    );
    // An answer for another server or number changes nothing.
    let n = applying(&mut harness);
    assert!(
        reply(
            &mut harness,
            StorageAsk::Cleanup(n + 1),
            applied(files_target())
        )
        .is_empty()
    );
    let other = harness.model.reply_arrived(
        crate::servers::ServerId(2),
        (
            crate::app::command::Asked::Storage(StorageAsk::Cleanup(n)),
            Ok(applied(files_target())),
        ),
        &harness.states,
    );
    assert!(other.is_empty() && panel(&harness).removal.is_some());
}
