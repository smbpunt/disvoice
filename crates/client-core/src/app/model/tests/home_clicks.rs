//! Home clicks (F153, F169 to F171): only the shown room is
//! marked as read, a card without unreads opens the remembered room, and the
//! forced return to the home folds "Talking about you".

use crate::state::Role;
use disvoice_protocol::ServerMessage;

use super::home::{busy, set_unread, unread};
use super::{ANNONCES, BOB, DISCUSSION, Harness, SALON, channel, message};
use crate::app::command::Command;
use crate::app::intent::Intent;
use crate::servers::ServerId;

/// Channels marked as read by these commands.
fn marked(commands: &[Command]) -> Vec<u64> {
    commands
        .iter()
        .filter_map(|command| {
            let Command::MarkRead { channel, .. } = command else {
                return None;
            };
            Some(channel.get())
        })
        .collect()
}

/// Displayed channel of the shown server.
fn shown(harness: &Harness) -> Option<u64> {
    harness
        .server_view()
        .groups
        .iter()
        .flat_map(|group| &group.channels)
        .find(|item| item.selected)
        .map(|item| item.id.get())
}

/// Two servers; "Deux" was opened on #annonces, then we went back
/// to the home, and Bob has written there since.
fn annonces_written_while_home() -> Harness {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Member);
    harness.connect(2, "Deux", Role::Member);
    harness.intent(Intent::SelectServer(ServerId(2)));
    assert_eq!(shown(&harness), Some(ANNONCES));
    harness.intent(Intent::OpenHome);
    let created = ServerMessage::MessageCreated {
        message: message(60, ANNONCES, BOB),
    };
    assert!(marked(&harness.message(ServerId(2), created)).is_empty());
    harness
}

/// F170: the #discussion entry opens this room and only marks it read,
/// not #annonces, the remembered room that was not seen.
#[test]
fn a_mention_entry_marks_only_its_channel_read() {
    let mut harness = annonces_written_while_home();
    let created = ServerMessage::MessageCreated {
        message: message(61, DISCUSSION, BOB),
    };
    harness.message(ServerId(2), created);
    let commands = harness.intent(Intent::OpenHomeChannel(ServerId(2), channel(DISCUSSION)));
    assert_eq!(shown(&harness), Some(DISCUSSION));
    assert_eq!(marked(&commands), [DISCUSSION]);
}

/// F169, F171: "Join" shows the voice room and joins it; no
/// text room is marked as read, #annonces keeps its unread.
#[test]
fn joining_from_home_marks_no_text_channel_read() {
    let mut harness = annonces_written_while_home();
    let commands = harness.intent(Intent::JoinFromHome(ServerId(2), channel(SALON)));
    assert!(marked(&commands).is_empty(), "{commands:?}");
    assert!(
        commands
            .iter()
            .any(|command| matches!(command, Command::JoinVoice { .. }))
    );
    assert_eq!(shown(&harness), Some(SALON));
    let annonces = harness
        .server_view()
        .groups
        .iter()
        .flat_map(|group| &group.channels)
        .find(|item| item.id == channel(ANNONCES))
        .and_then(|item| item.unread.clone());
    assert_eq!(annonces.as_deref(), Some("1"));
}

/// F153, F171: a card or a pill of a server without unreads opens
/// the server on its remembered room, which does not change.
#[test]
fn a_server_without_unread_opens_on_its_remembered_channel() {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Member);
    harness.connect(2, "Deux", Role::Member);
    harness.intent(Intent::SelectServer(ServerId(2)));
    harness.intent(Intent::SelectChannel(channel(DISCUSSION)));
    harness.intent(Intent::OpenHome);
    set_unread(&mut harness, 2, "Deux", Vec::new());
    harness.intent(Intent::OpenHomeCard(ServerId(2)));
    assert_eq!(harness.server_view().id, ServerId(2));
    assert_eq!(shown(&harness), Some(DISCUSSION));
}

/// F164, F170: removing the displayed server brings back the home, the
/// "Talking about you" column folded as by "← Home".
#[test]
fn removing_the_shown_server_folds_the_mentions() {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Member);
    harness.connect(2, "Deux", Role::Member);
    harness.connect(3, "Trois", Role::Member);
    let everywhere = vec![
        unread(ANNONCES, 1, 1, 0),
        unread(DISCUSSION, 1, 1, 0),
        unread(SALON, 1, 1, 0),
    ];
    set_unread(&mut harness, 1, "Un", everywhere);
    set_unread(&mut harness, 3, "Trois", vec![unread(DISCUSSION, 1, 1, 0)]);
    harness.intent(Intent::OpenHome);
    harness.intent(Intent::ShowAllMentions);
    assert_eq!(busy(&harness).mentions.len(), 4);
    harness.intent(Intent::SelectServer(ServerId(2)));
    harness.intent(Intent::RemoveServer(ServerId(2)));
    harness.intent(Intent::ConfirmRemoveServer);
    let page = busy(&harness);
    assert_eq!(page.mentions.len(), 3);
    assert!(page.more_mentions.is_some());
}
