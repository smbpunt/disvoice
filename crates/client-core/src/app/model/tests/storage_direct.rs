//! Direct messages, the picture of the server and the link previews in the
//! storage tab (F369, F370, F389): their lines, then « Supprimer les messages privés de
//! plus de N jours », shown before it is confirmed and never sent
//! without that.

use disvoice_protocol::{
    CleanupAction, CleanupCount, CleanupReport, CleanupTarget, ClientMessage, Days, DeletionPolicy,
    FileRequest, MessageId, RequestId, ServerMessage,
};

use super::storage::{A, asked, panel, read_tab, reply, storage};
use super::{DISCUSSION, Harness, channel};
use crate::app::intent::{CleanupChoice, Field, Intent, StorageIntent};
use crate::app::model::storage::StorageAsk;

fn line(harness: &Harness, label: &str) -> Option<String> {
    let tab = panel(harness).storage?;
    let lines = tab.figures?.lines;
    lines
        .into_iter()
        .find(|line| line.label == label)
        .map(|line| line.value)
}

fn direct_plan(days: u64) -> ServerMessage {
    ServerMessage::CleanupPlan(CleanupReport {
        request_id: RequestId(10),
        target: CleanupTarget::DirectMessagesOlderThan {
            days: Days::new(days).unwrap(),
        },
        count: CleanupCount {
            messages: 1240,
            files: 85,
            bytes: 310 << 20,
        },
    })
}

/// Asks what removing the direct messages older than the typed days
/// removes: the number of the preview, and what it targets.
fn preview(harness: &mut Harness) -> (u64, CleanupTarget) {
    let plan = storage(StorageIntent::Plan(CleanupChoice::DirectOlderThan));
    match asked(&harness.intent(plan)) {
        Some((
            ClientMessage::Files(FileRequest::PlanCleanup { target }),
            StorageAsk::Preview(n),
        )) => (n, target),
        other => panic!("preview expected, got {other:?}"),
    }
}

/// F369: the weight of the direct messages and of the picture of the
/// server have their lines.
#[test]
fn the_direct_messages_and_the_server_picture_have_their_lines() {
    let harness = read_tab();
    assert_eq!(
        line(&harness, "Messages privés").as_deref(),
        Some(
            "12 conversations · 1\u{202f}240 messages · 85 fichiers · 310 Mo (déjà comptés dans les fichiers)"
        )
    );
    assert_eq!(
        line(&harness, "Photo du serveur").as_deref(),
        Some("150 Ko (déjà comptée dans les fichiers)")
    );
}

/// F389: the pictures of the link previews have their line, counted in the
/// files and in no member's quota.
#[test]
fn the_link_previews_have_their_line() {
    let harness = read_tab();
    assert_eq!(
        line(&harness, "Aperçus de liens").as_deref(),
        Some("512 Ko (déjà comptés dans les fichiers, hors quota des membres)")
    );
}

/// F370: the typed days are asked for a preview, which is shown before
/// the confirmation; only "Confirm" sends `apply_cleanup`, deletions
/// allowed.
#[test]
fn the_direct_purge_is_shown_before_it_is_confirmed() {
    let mut harness = read_tab();
    assert!(harness.intent(storage(StorageIntent::Confirm)).is_empty());
    harness.intent(Intent::Edit(Field::CleanupDirectDays, "30".to_owned()));
    let (number, action) = preview(&mut harness);
    let days = Days::new(30).unwrap();
    assert_eq!(action, CleanupTarget::DirectMessagesOlderThan { days });
    // Nothing is sent while the preview is not there.
    assert!(harness.intent(storage(StorageIntent::Confirm)).is_empty());
    reply(&mut harness, StorageAsk::Preview(number), direct_plan(30));
    let removal = panel(&harness).removal.unwrap();
    assert_eq!(
        removal.text,
        "Supprimer les messages privés de plus de 30 jours : 1\u{202f}240 messages, 85 fichiers, 310 Mo."
    );
    let commands = harness.intent(removal.confirm.unwrap());
    let Some((ClientMessage::Files(FileRequest::ApplyCleanup(apply)), StorageAsk::Cleanup(_))) =
        asked(&commands)
    else {
        panic!("cleanup expected, got {commands:?}");
    };
    assert_eq!(
        apply.target,
        CleanupAction::DirectMessagesOlderThan { days }
    );
    assert_eq!(apply.deletions, DeletionPolicy::Allow);
}

/// F370: days that are not a number are refused in the tab, nothing
/// asked; "Cancel" of a preview sends nothing.
#[test]
fn wrong_days_or_a_cancelled_preview_send_nothing() {
    let mut harness = read_tab();
    harness.intent(Intent::Edit(Field::CleanupDirectDays, "abc".to_owned()));
    let plan = storage(StorageIntent::Plan(CleanupChoice::DirectOlderThan));
    assert!(harness.intent(plan).is_empty());
    assert!(panel(&harness).error.is_some());

    harness.intent(Intent::Edit(Field::CleanupDirectDays, "365".to_owned()));
    let (number, _) = preview(&mut harness);
    reply(&mut harness, StorageAsk::Preview(number), direct_plan(365));
    let commands = harness.intent(Intent::Cancel);
    assert!(commands.is_empty(), "{commands:?}");
    assert_eq!(panel(&harness).removal, None);
    assert!(harness.intent(storage(StorageIntent::Confirm)).is_empty());
}

/// F370: the purge spares the pinned; a message pinned or unpinned once
/// its preview is shown outdates it: "Confirm" asks it again and sends no
/// cleanup.
#[test]
fn a_pin_outdates_the_preview_of_the_purge() {
    for unpinned in [false, true] {
        let mut harness = read_tab();
        let (number, _) = preview(&mut harness);
        reply(&mut harness, StorageAsk::Preview(number), direct_plan(365));
        assert!(panel(&harness).removal.unwrap().confirm.is_some());
        let (channel_id, message_id) = (channel(DISCUSSION), MessageId::new(1).unwrap());
        let pin = if unpinned {
            ServerMessage::MessageUnpinned {
                channel_id,
                message_id,
            }
        } else {
            ServerMessage::MessagePinned {
                channel_id,
                message_id,
            }
        };
        harness.message(A, pin);
        let commands = harness.intent(storage(StorageIntent::Confirm));
        assert!(
            matches!(
                asked(&commands),
                Some((
                    ClientMessage::Files(FileRequest::PlanCleanup { .. }),
                    StorageAsk::Preview(_)
                ))
            ),
            "{commands:?}"
        );
    }
}

/// F370: 0 and 3651 days are refused in the tab, nothing asked; 1 and
/// 3650 are asked.
#[test]
fn the_days_of_the_purge_are_bounded() {
    for (typed, accepted) in [("0", false), ("3651", false), ("1", true), ("3650", true)] {
        let mut harness = read_tab();
        harness.intent(Intent::Edit(Field::CleanupDirectDays, typed.to_owned()));
        let plan = storage(StorageIntent::Plan(CleanupChoice::DirectOlderThan));
        let commands = harness.intent(plan);
        assert_eq!(asked(&commands).is_some(), accepted, "{typed}");
        assert_eq!(panel(&harness).error.is_some(), !accepted, "{typed}");
    }
}

/// F512: only the background image of a theme weighs in the files: without
/// one, with a theme or not, its line says so.
#[test]
fn a_theme_without_image_says_so() {
    let (mut harness, number) = super::storage::storage_tab();
    let mut report = super::storage::figures(super::storage::GIB);
    if let ServerMessage::Storage(figures) = &mut report {
        figures.server_theme_bytes = 0;
    }
    reply(&mut harness, StorageAsk::Figures(number), report);
    assert_eq!(
        line(&harness, "Thème du serveur").as_deref(),
        Some("aucune image")
    );
}

/// F369: a server without picture says « aucune » on its line.
#[test]
fn a_server_without_picture_says_none() {
    let (mut harness, number) = super::storage::storage_tab();
    let mut report = super::storage::figures(super::storage::GIB);
    if let ServerMessage::Storage(figures) = &mut report {
        figures.server_photo_bytes = 0;
    }
    reply(&mut harness, StorageAsk::Figures(number), report);
    assert_eq!(
        line(&harness, "Photo du serveur").as_deref(),
        Some("aucune")
    );
}
