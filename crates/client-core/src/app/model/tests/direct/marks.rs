//! "Typing…" and "Seen" (F286 extended, F327, F328, F333), on the
//! model's clock: never the real one.

use std::sync::Arc;
use std::time::Duration;

use disvoice_protocol::{
    ClientMessage, DirectEvent, DirectRequest, MessageId, Nickname, ProfileEvent, ServerMessage,
    Status,
};

use super::super::storage::{TestClock, advance};
use super::super::{BOB, Harness, ME, user};
use super::groups::{GROUP, in_group, our_group, trio};
use super::{BOB_PLACE, SERVER, listed, open, place, said, with_bob};
use crate::app::command::Command;
use crate::app::intent::{Field, Intent, ProfileIntent};
use crate::state::conversations::fixtures::{group_of, participant};

fn stopped(mut harness: Harness) -> Harness {
    harness.model.storage.clock = Arc::new(TestClock::stopped());
    harness
}

fn typing(harness: &mut Harness, place_id: u64, writer: u64) {
    harness.message(
        SERVER,
        ServerMessage::Direct(DirectEvent::Typing {
            channel_id: place(place_id),
            user_id: user(writer),
        }),
    );
}

fn shown_typing(harness: &Harness) -> Option<String> {
    harness
        .server_view()
        .chat()
        .and_then(|chat| chat.typing.clone())
}

fn seen(harness: &mut Harness, place_id: u64, reader: u64, message: u64) {
    harness.message(
        SERVER,
        ServerMessage::Direct(DirectEvent::ReadReceipt {
            channel_id: place(place_id),
            user_id: user(reader),
            message_id: MessageId::new(message).unwrap(),
        }),
    );
}

/// "Seen" of each message shown, by message.
fn receipts(harness: &Harness) -> Vec<(u64, String)> {
    let view = harness.server_view();
    view.chat()
        .unwrap()
        .messages
        .iter()
        .filter_map(|message| message.seen.clone().map(|seen| (message.id.get(), seen)))
        .collect()
}

fn mine(harness: &mut Harness, place_id: u64, id: u64) {
    harness.message(
        SERVER,
        ServerMessage::MessageCreated {
            message: said(id, place_id, (ME, "alice"), 2_000 + id as i64),
        },
    );
}

fn signals(commands: &[Command]) -> usize {
    commands
        .iter()
        .filter(|command| {
            matches!(
                command,
                Command::Request {
                    message: ClientMessage::Direct(DirectRequest::Typing { .. }),
                    ..
                }
            )
        })
        .count()
}

/// F327: one, two, then three writers; gone 6 s after their last signal,
/// and at their message.
#[test]
fn writers_are_said_and_go_after_six_seconds_or_at_their_message() {
    let mut harness = stopped(in_group(ME));
    assert_eq!(shown_typing(&harness), None);
    typing(&mut harness, GROUP, BOB);
    assert_eq!(shown_typing(&harness).as_deref(), Some("bob écrit…"));
    typing(&mut harness, GROUP, 3);
    assert_eq!(
        shown_typing(&harness).as_deref(),
        Some("bob et carl écrivent…")
    );
    harness.message(
        SERVER,
        ServerMessage::MessageCreated {
            message: said(90, GROUP, (3, "carl"), 3_000),
        },
    );
    assert_eq!(shown_typing(&harness).as_deref(), Some("bob écrit…"));
    advance(&mut harness, Duration::from_millis(5_900));
    assert_eq!(shown_typing(&harness).as_deref(), Some("bob écrit…"));
    advance(&mut harness, Duration::from_millis(100));
    assert_eq!(shown_typing(&harness), None);
    assert!(harness.model.typing_shown(), "until the engine's refresh");
    harness.model.typing_tick();
    assert!(!harness.model.typing_shown());
}

/// F327: three writers or more are "several people".
#[test]
fn three_writers_are_several_people() {
    let mut four = trio();
    four.push(participant(4, "dan"));
    let mut harness = stopped(listed(vec![group_of(GROUP, four, (user(ME), None))]));
    open(&mut harness, GROUP);
    for writer in [BOB, 3, 4] {
        typing(&mut harness, GROUP, writer);
    }
    assert_eq!(
        shown_typing(&harness).as_deref(),
        Some("Plusieurs personnes écrivent…")
    );
}

/// F327, F286 extended: three seconds of typing send one signal; none
/// while Invisible out of voice; none in a channel.
#[test]
fn one_signal_per_three_seconds_and_none_when_invisible() {
    let mut harness = stopped(in_group(ME));
    let mut sent = Vec::new();
    for text in ["s", "sa", "sal", "salu"] {
        sent.push(signals(
            &harness.intent(Intent::Edit(Field::Composer, text.into())),
        ));
        advance(&mut harness, Duration::from_secs(1));
    }
    assert_eq!(
        sent,
        [1, 0, 0, 1],
        "one over the first 3 s, the next at 3 s"
    );
    assert_eq!(
        signals(&harness.intent(Intent::Edit(Field::Composer, "salut".into()))),
        0,
        "within the 3 s of the second"
    );

    harness.intent(Intent::Profile(ProfileIntent::ChooseStatus(
        Status::Invisible,
    )));
    advance(&mut harness, Duration::from_secs(10));
    let commands = harness.intent(Intent::Edit(Field::Composer, "salut !".into()));
    assert_eq!(signals(&commands), 0, "Invisible out of voice");
    harness.states.voice = Some((SERVER, super::super::channel(super::super::SALON)));
    let commands = harness.intent(Intent::Edit(Field::Composer, "salut !!".into()));
    assert_eq!(signals(&commands), 1, "Invisible in voice on this server");

    let mut harness = stopped(listed(Vec::new()));
    harness.intent(Intent::SelectChannel(super::super::channel(
        super::super::DISCUSSION,
    )));
    let commands = harness.intent(Intent::Edit(Field::Composer, "salut".into()));
    assert_eq!(signals(&commands), 0, "not in a channel");
}

/// F328: « Vu » stands under my last message bob read, and moves on.
#[test]
fn seen_stands_under_the_right_message_and_moves_on() {
    let mut harness = stopped(listed(vec![with_bob(2_000, false)]));
    open(&mut harness, BOB_PLACE);
    mine(&mut harness, BOB_PLACE, 80);
    mine(&mut harness, BOB_PLACE, 81);
    assert!(receipts(&harness).is_empty());
    seen(&mut harness, BOB_PLACE, BOB, 80);
    assert_eq!(receipts(&harness), [(80, "Vu".to_owned())]);
    seen(&mut harness, BOB_PLACE, BOB, 81);
    assert_eq!(receipts(&harness), [(81, "Vu".to_owned())]);
}

/// F328, F333: in a group, « Vu par » names three readers then the
/// others' count, with the nicknames of the moment.
#[test]
fn seen_by_names_three_then_counts_with_new_nicknames() {
    let mut all = trio();
    all.extend((4..=7).map(|id| participant(id, &format!("m{id}"))));
    let mut harness = stopped(listed(vec![group_of(GROUP, all, (user(ME), None))]));
    open(&mut harness, GROUP);
    mine(&mut harness, GROUP, 80);
    for reader in [BOB, 3, 4] {
        seen(&mut harness, GROUP, reader, 80);
    }
    assert_eq!(
        receipts(&harness),
        [(80, "Vu par bob, carl, m4".to_owned())]
    );
    for reader in [5, 6, 7] {
        seen(&mut harness, GROUP, reader, 80);
    }
    harness.message(
        SERVER,
        ServerMessage::Profile(ProfileEvent::NicknameChanged {
            user_id: user(BOB),
            nickname: Nickname::new("robert").unwrap(),
        }),
    );
    assert_eq!(
        receipts(&harness),
        [(80, "Vu par robert, carl, m4 et 3 autres".to_owned())]
    );
    typing(&mut harness, GROUP, BOB);
    assert_eq!(shown_typing(&harness).as_deref(), Some("robert écrit…"));
}

/// A writer of another conversation is not shown here.
#[test]
fn a_writer_elsewhere_is_not_shown() {
    let mut harness = stopped(listed(vec![with_bob(2_000, false), our_group(ME)]));
    open(&mut harness, BOB_PLACE);
    typing(&mut harness, GROUP, BOB);
    assert_eq!(shown_typing(&harness), None);
}

/// F328: « Vu » stands under my message, never under bob's in between.
#[test]
fn seen_never_stands_under_another_s_message() {
    let mut harness = stopped(listed(vec![with_bob(2_000, false)]));
    open(&mut harness, BOB_PLACE);
    mine(&mut harness, BOB_PLACE, 80);
    harness.message(
        SERVER,
        ServerMessage::MessageCreated {
            message: said(81, BOB_PLACE, (BOB, "bob"), 2_500),
        },
    );
    seen(&mut harness, BOB_PLACE, BOB, 81);
    assert_eq!(receipts(&harness), [(80, "Vu".to_owned())]);
}

/// F327: nothing is announced in a read-only conversation.
#[test]
fn no_signal_in_a_read_only_conversation() {
    let mut parts = with_bob(2_000, false).parts().clone();
    parts.state = disvoice_protocol::ConversationState::ReadOnly;
    let read_only = disvoice_protocol::Conversation::new(parts).unwrap();
    let mut harness = stopped(listed(vec![read_only]));
    open(&mut harness, BOB_PLACE);
    let commands = harness.intent(Intent::Edit(Field::Composer, "salut".into()));
    assert_eq!(signals(&commands), 0);
}
