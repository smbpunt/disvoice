//! Notifications of the conversations (F341 to F345, F360): a direct
//! message warns by default, with the "Direct message" sound and its own
//! place line; a group goes the same way; a server set to "Nothing" takes
//! its conversations along.

use disvoice_protocol::{
    Attachment, DirectEvent, FileId, FileKind, FileName, FileSize, ServerMessage, TextContent,
};

use super::groups::{GROUP, our_group};
use super::{BOB_PLACE, SERVER, listed, place, with, with_bob};
use crate::app::command::{Command, NotifyCommand};
use crate::app::intent::{DesktopIntent, Intent, LevelTarget, NotifyIntent};
use crate::audio::CueKind;
use crate::desktop::SystemNotification;
use crate::notify::{Level, PlaceKind};
use crate::state::conversations::fixtures::direct;
use crate::state::conversations::fixtures::said;

use super::super::{BOB, Harness, ME};

/// Bob's conversation and our group listed, the window behind.
fn behind() -> Harness {
    let mut harness = listed(vec![with_bob(1_000, false), our_group(ME)]);
    harness.intent(Intent::Desktop(DesktopIntent::Foreground(false)));
    harness
}

fn created(harness: &mut Harness, id: u64, in_place: u64) -> Vec<Command> {
    let message = said(id, in_place, (BOB, "bob"), 5_000 + id as i64);
    harness.message(SERVER, ServerMessage::MessageCreated { message })
}

/// Chooses `level` for `target` in its menu (F342).
fn choose(harness: &mut Harness, target: LevelTarget, level: Level) {
    harness.intent(Intent::Notify(NotifyIntent::OpenMenu(target)));
    harness.intent(Intent::Notify(NotifyIntent::SetLevel(target, level)));
}

fn shown(commands: &[Command]) -> Vec<SystemNotification> {
    commands
        .iter()
        .filter_map(|command| match command {
            Command::Notify(NotifyCommand::Show(notification)) => Some(notification.clone()),
            _ => None,
        })
        .collect()
}

fn cues(commands: &[Command]) -> Vec<CueKind> {
    commands
        .iter()
        .filter_map(|command| match command {
            Command::Cue(kind) => Some(*kind),
            _ => None,
        })
        .collect()
}

/// F341, F342, F345, F360: any message of a conversation warns by
/// default ("All"), « {serveur} · message privé » for two, « {serveur} ·
/// {groupe} » for a group, always with the "Direct message" sound.
#[test]
fn a_conversation_warns_of_every_message() {
    let mut harness = behind();
    let direct = created(&mut harness, 80, BOB_PLACE);
    let notifications = shown(&direct);
    assert_eq!(notifications.len(), 1);
    assert_eq!(notifications[0].subtitle, "Chez nous · message privé");
    assert_eq!(notifications[0].body, "message 80");
    assert_eq!(cues(&direct), [CueKind::DirectMessage]);
    let group = created(&mut harness, 81, GROUP);
    let notifications = shown(&group);
    assert_eq!(notifications.len(), 1);
    assert_eq!(notifications[0].subtitle, "Chez nous · bob, carl");
    assert_eq!(cues(&group), [CueKind::DirectMessage]);
}

/// F342, F343: a server set to "Nothing" silences its conversations
/// without their own level; one set apart still warns.
#[test]
fn a_conversation_inherits_nothing_from_its_server() {
    let mut harness = behind();
    choose(&mut harness, LevelTarget::Server, Level::Nothing);
    let silent = created(&mut harness, 80, BOB_PLACE);
    assert!(shown(&silent).is_empty() && cues(&silent).is_empty());
    let row = |harness: &Harness| {
        super::section(harness)
            .rows
            .into_iter()
            .find(|row| row.channel == place(BOB_PLACE))
            .expect("bob's row")
    };
    assert!(row(&harness).muted);
    assert_eq!(row(&harness).unread, None, "no pill");
    choose(
        &mut harness,
        LevelTarget::Place(place(BOB_PLACE)),
        Level::All,
    );
    assert!(!row(&harness).muted);
    assert_eq!(shown(&created(&mut harness, 81, BOB_PLACE)).len(), 1);
}

/// F345: a message without text names its first file.
#[test]
fn a_file_without_text_is_named() {
    let mut harness = behind();
    let mut message = said(82, BOB_PLACE, (BOB, "bob"), 6_000);
    let attachment = Attachment {
        id: FileId::new(9).unwrap(),
        name: FileName::new("plan.pdf").unwrap(),
        size: FileSize::new(2048).unwrap(),
        kind: FileKind::File,
    };
    message.content = TextContent::new(None, vec![attachment]).unwrap().into();
    let commands = harness.message(SERVER, ServerMessage::MessageCreated { message });
    assert_eq!(shown(&commands)[0].body, "plan.pdf");
}

/// F343: one conversation set to "Nothing" is silent and crossed; the
/// group beside it still warns.
#[test]
fn one_conversation_set_to_nothing_is_silent_alone() {
    let mut harness = behind();
    choose(
        &mut harness,
        LevelTarget::Place(place(BOB_PLACE)),
        Level::Nothing,
    );
    let silent = created(&mut harness, 80, BOB_PLACE);
    assert!(shown(&silent).is_empty() && cues(&silent).is_empty());
    let rows = super::section(&harness).rows;
    let bob = rows.iter().find(|row| row.channel == place(BOB_PLACE));
    assert!(bob.is_some_and(|row| row.muted && row.unread.is_none()));
    assert_eq!(shown(&created(&mut harness, 81, GROUP)).len(), 1);
}

/// F341: the first message of a new conversation, opened live, warns.
#[test]
fn the_first_message_of_a_new_conversation_warns() {
    let mut harness = listed(Vec::new());
    harness.intent(Intent::Desktop(DesktopIntent::Foreground(false)));
    let first = said(70, BOB_PLACE, (BOB, "bob"), 3_000);
    let conversation = direct(BOB_PLACE, with(BOB, "bob"), 3_000, (Some(first.clone()), 1));
    harness.message(
        SERVER,
        ServerMessage::Direct(DirectEvent::ConversationOpened { conversation }),
    );
    let commands = harness.message(SERVER, ServerMessage::MessageCreated { message: first });
    assert_eq!(shown(&commands).len(), 1);
    assert_eq!(cues(&commands), [CueKind::DirectMessage]);
}

/// I1: a closed conversation loses its level, saved so: the server may
/// give its identifier to the next place.
#[test]
fn a_closed_conversation_loses_its_level() {
    let mut harness = behind();
    choose(
        &mut harness,
        LevelTarget::Place(place(BOB_PLACE)),
        Level::Nothing,
    );
    let own = |harness: &Harness| {
        harness
            .model
            .levels(SERVER)
            .own(place(BOB_PLACE), PlaceKind::Conversation)
    };
    assert_eq!(own(&harness), Some(Level::Nothing));
    let commands = harness.message(
        SERVER,
        ServerMessage::Direct(DirectEvent::ConversationClosed {
            channel_id: place(BOB_PLACE),
        }),
    );
    assert_eq!(own(&harness), None);
    assert!(
        commands
            .iter()
            .any(|command| matches!(command, Command::SaveNotifications(_)))
    );
}
