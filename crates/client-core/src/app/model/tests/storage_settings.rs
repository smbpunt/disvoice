//! Retention of a channel chosen by an admin (F258): a shorter one shown
//! before it is applied, a longer one applied at once, the same one
//! sending nothing; the choice stays open until the server's layout shows
//! it, so a refusal keeps it.

use disvoice_protocol::{
    CategoryInfo, ChannelInfo, CleanupTarget, ClientMessage, ErrorCode, FileRequest, MessageId,
    Retention, ServerMessage,
};

use super::storage::{A, asked, panel, plan, read_tab, reply, sent, storage};
use super::{DISCUSSION, Harness, channel};
use crate::app::command::{Command, Purpose};
use crate::app::intent::StorageIntent;
use crate::app::model::storage::StorageAsk;
use crate::i18n::StorageAction;
use crate::servers::RequestError;

/// Retention of "discussion" being chosen: files forever, messages
/// `messages`, then applied.
fn choose(harness: &mut Harness, messages: Retention) -> Vec<Command> {
    harness.intent(storage(StorageIntent::EditRetention(channel(DISCUSSION))));
    harness.intent(storage(StorageIntent::KeepMessages(messages)));
    harness.intent(storage(StorageIntent::ApplyRetention))
}

fn target(messages: Retention) -> CleanupTarget {
    CleanupTarget::Retention {
        channel_id: channel(DISCUSSION),
        keep_files: Retention::Forever,
        keep_messages: messages,
    }
}

fn retention_sent(messages: Retention) -> Option<ClientMessage> {
    Some(ClientMessage::Files(FileRequest::SetChannelRetention {
        channel_id: channel(DISCUSSION),
        keep_files: Retention::Forever,
        keep_messages: messages,
    }))
}

/// Number of the retention preview asked.
fn preview_number(commands: &[Command], messages: Retention) -> u64 {
    match asked(commands) {
        Some((
            ClientMessage::Files(FileRequest::PlanCleanup { target: asked }),
            StorageAsk::Preview(n),
        )) if asked == target(messages) => n,
        other => panic!("retention preview expected, got {other:?}"),
    }
}

/// The layout of the server, with "discussion" keeping its messages
/// `messages`.
fn layout(harness: &Harness, messages: Retention) -> ServerMessage {
    let state = &harness.states.servers[&A];
    let categories: Vec<CategoryInfo> = state.categories().to_vec();
    let mut channels: Vec<ChannelInfo> = state.channels().to_vec();
    for info in &mut channels {
        if info.id == channel(DISCUSSION) {
            info.keep_messages = messages;
        }
    }
    ServerMessage::LayoutChanged {
        categories,
        channels,
    }
}

/// F258: a shorter retention shows first what it removes at once, then
/// is applied; the choice closes when the layout shows it.
#[test]
fn a_shorter_retention_is_shown_first() {
    let mut harness = read_tab();
    harness.intent(storage(StorageIntent::EditRetention(channel(DISCUSSION))));
    harness.intent(storage(StorageIntent::KeepMessages(Retention::Days30)));
    let editor = panel(&harness).retention.unwrap();
    assert!(editor.messages[2].selected && editor.files[0].selected);
    let commands = harness.intent(storage(StorageIntent::ApplyRetention));
    assert_eq!(sent(&commands), None);
    let n = preview_number(&commands, Retention::Days30);
    reply(
        &mut harness,
        StorageAsk::Preview(n),
        plan(target(Retention::Days30), 85),
    );
    assert!(
        panel(&harness)
            .removal
            .unwrap()
            .text
            .starts_with("Garder les fichiers toujours et les messages 30 jours dans #discussion")
    );
    let commands = harness.intent(storage(StorageIntent::Confirm));
    assert_eq!(sent(&commands), retention_sent(Retention::Days30));
    assert!(panel(&harness).retention.is_some());
    let shown = layout(&harness, Retention::Days30);
    harness.message(A, shown);
    assert_eq!(panel(&harness).retention, None);
}

/// A longer retention is applied without a preview; the same one sends
/// nothing and closes the choice.
#[test]
fn a_longer_or_same_retention_is_applied_at_once() {
    let mut harness = read_tab();
    let shorter = layout(&harness, Retention::Days30);
    harness.message(A, shorter);
    let commands = choose(&mut harness, Retention::Days365);
    assert_eq!(asked(&commands), None);
    assert_eq!(sent(&commands), retention_sent(Retention::Days365));

    let commands = choose(&mut harness, Retention::Days30);
    assert!(commands.is_empty());
    assert_eq!(panel(&harness).retention, None);
}

/// A refused retention keeps the choice open, the refusal said.
#[test]
fn a_refused_retention_keeps_the_choice() {
    let mut harness = read_tab();
    let shorter = layout(&harness, Retention::Days30);
    harness.message(A, shorter);
    choose(&mut harness, Retention::Days365);
    harness.model.request_failed(
        A,
        Purpose::Storage(StorageAction::Retention),
        &RequestError::Rejected(ErrorCode::Forbidden),
    );
    let view = panel(&harness);
    assert!(view.retention.is_some());
    assert!(view.error.unwrap().starts_with("Rétention impossible"));
}

/// The refusal of a request of another server is not said in this
/// server's menu: it goes to the notice bar.
#[test]
fn a_refusal_of_another_server_stays_out_of_the_menu() {
    let mut harness = read_tab();
    harness.model.request_failed(
        crate::servers::ServerId(2),
        Purpose::Storage(StorageAction::Limits),
        &RequestError::Rejected(ErrorCode::Forbidden),
    );
    assert_eq!(panel(&harness).error, None);
    assert!(harness.view().notice.is_some());
}

/// Another duration chosen drops the preview shown; a message pinned or
/// unpinned in the channel outdates the preview, asked again instead of
/// confirmed.
#[test]
fn a_retention_preview_follows_the_choice_and_the_pins() {
    let mut harness = read_tab();
    let n = preview_number(&choose(&mut harness, Retention::Days30), Retention::Days30);
    reply(
        &mut harness,
        StorageAsk::Preview(n),
        plan(target(Retention::Days30), 85),
    );
    harness.intent(storage(StorageIntent::KeepMessages(Retention::Days7)));
    assert_eq!(panel(&harness).removal, None);
    assert!(harness.intent(storage(StorageIntent::Confirm)).is_empty());

    let n = preview_number(
        &harness.intent(storage(StorageIntent::ApplyRetention)),
        Retention::Days7,
    );
    reply(
        &mut harness,
        StorageAsk::Preview(n),
        plan(target(Retention::Days7), 85),
    );
    let pinned = ServerMessage::MessagePinned {
        channel_id: channel(DISCUSSION),
        message_id: MessageId::new(1).unwrap(),
    };
    harness.message(A, pinned);
    let commands = harness.intent(storage(StorageIntent::Confirm));
    assert_eq!(sent(&commands), None);
    preview_number(&commands, Retention::Days7);
}
