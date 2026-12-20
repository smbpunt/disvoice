//! The participants of a group (F379, F380): the menu of a right click
//! that removes one, the question before, the header actions of a direct
//! message.

use disvoice_protocol::{
    ClientMessage, ConversationChange, DirectEvent, DirectRequest, ServerMessage,
};

use super::super::{BOB, Harness, ME, user};
use super::groups::{GROUP, in_group, online, our_group, trio};
use super::{BOB_PLACE, SERVER, listed, open, place, with_bob};
use crate::app::command::Command;
use crate::app::intent::{DirectIntent, Intent, ParticipantIntent};
use crate::app::modal::Modal;
use crate::app::view::{MemberMenuView, ModalView, RemoveParticipantView};
use crate::state::conversations::fixtures::update_of;

const CARL: u64 = 3;

fn participant(action: ParticipantIntent) -> Intent {
    Intent::Direct(DirectIntent::Participant(action))
}

/// The menu of `id` in the right column, if it has one.
fn menu_of(harness: &Harness, id: u64) -> Option<MemberMenuView> {
    let view = harness.server_view();
    view.members
        .members
        .iter()
        .find(|member| member.user == user(id))
        .and_then(|member| member.menu.clone())
}

/// The question displayed.
fn question(harness: &Harness) -> RemoveParticipantView {
    match harness.view().modal {
        Some(ModalView::RemoveParticipant(question)) => question,
        other => panic!("no question: {other:?}"),
    }
}

/// F379, F380: the manager has the right click on the others, and never
/// on themself; another participant has none.
#[test]
fn only_the_manager_has_a_menu_on_the_others() {
    let mine = in_group(ME);
    assert!(menu_of(&mine, ME).is_none(), "never myself");
    assert!(menu_of(&mine, BOB).is_some());
    assert!(menu_of(&mine, CARL).is_some());

    let theirs = in_group(BOB);
    for id in [ME, BOB, CARL] {
        assert!(menu_of(&theirs, id).is_none(), "{id}");
    }
}

/// F380: the right click opens « Retirer du groupe » on that participant
/// only; any other action closes the menu.
#[test]
fn the_right_click_opens_the_entry_on_that_participant() {
    let mut harness = in_group(ME);
    assert_eq!(menu_of(&harness, BOB).unwrap().remove, None, "closed");
    let open = menu_of(&harness, BOB).unwrap().open;
    harness.intent(open);
    let entry = menu_of(&harness, BOB).unwrap().remove.expect("entry");
    assert_eq!(entry.0, "Retirer du groupe");
    assert_eq!(menu_of(&harness, CARL).unwrap().remove, None);
    harness.intent(participant(ParticipantIntent::CloseMenu));
    assert_eq!(menu_of(&harness, BOB).unwrap().remove, None);
}

/// F380: a window that opens over the chat closes the menu, as it does
/// for the menu of a message.
#[test]
fn a_window_over_the_chat_closes_the_menu() {
    let mut harness = in_group(ME);
    let open = menu_of(&harness, BOB).unwrap().open;
    harness.intent(open);
    assert!(harness.model.direct.participant_menu.is_some());
    harness
        .model
        .modals
        .push(Modal::ConfirmRemoval(crate::servers::ServerId(1)));
    online(&mut harness, 9, "zed");
    assert_eq!(harness.model.direct.participant_menu, None);
}

/// F380: no menu opens for another participant, nor on myself.
#[test]
fn no_menu_opens_without_the_right() {
    let mut harness = in_group(BOB);
    harness.intent(participant(ParticipantIntent::OpenMenu(
        place(GROUP),
        user(CARL),
    )));
    assert_eq!(harness.model.direct.participant_menu, None);
    let mut harness = in_group(ME);
    harness.intent(participant(ParticipantIntent::OpenMenu(
        place(GROUP),
        user(ME),
    )));
    assert_eq!(harness.model.direct.participant_menu, None);
}

/// F380: the entry asks first, « Annuler » sends nothing, « Retirer »
/// sends the removal.
#[test]
fn removing_asks_first_and_cancel_sends_nothing() {
    let mut harness = in_group(ME);
    let open = menu_of(&harness, BOB).unwrap().open;
    harness.intent(open);
    let entry = menu_of(&harness, BOB).unwrap().remove.unwrap().1;
    assert!(harness.intent(entry.clone()).is_empty());
    let asked = question(&harness);
    assert_eq!(asked.question, "Retirer bob du groupe ?");
    assert_eq!(asked.cancel.0, "Annuler");
    assert_eq!(asked.confirm.0, "Retirer");
    assert!(harness.intent(asked.cancel.1).is_empty());
    assert!(harness.view().modal.is_none());

    harness.intent(entry);
    let commands = harness.intent(question(&harness).confirm.1);
    assert!(matches!(
        commands.as_slice(),
        [Command::Request {
            message: ClientMessage::Direct(DirectRequest::RemoveParticipant {
                channel_id,
                user_id,
            }),
            ..
        }] if *channel_id == place(GROUP) && *user_id == user(BOB)
    ));
    assert!(harness.view().modal.is_none());
}

/// F380: Escape cancels the question and sends nothing.
#[test]
fn escape_cancels_the_question() {
    let mut harness = in_group(ME);
    harness.intent(participant(ParticipantIntent::Remove(
        place(GROUP),
        user(BOB),
    )));
    assert!(matches!(
        harness.view().modal,
        Some(ModalView::RemoveParticipant(_))
    ));
    assert!(harness.intent(Intent::Cancel).is_empty());
    assert!(harness.view().modal.is_none());
}

/// F380: the question closes when the participant leaves the group, or
/// when I am no longer its manager.
#[test]
fn the_question_closes_when_the_participant_or_the_right_goes() {
    let mut harness = in_group(ME);
    harness.intent(participant(ParticipantIntent::Remove(
        place(GROUP),
        user(BOB),
    )));
    assert!(harness.view().modal.is_some());
    let update = update_of(
        &our_group(ME),
        vec![trio().remove(0), trio().remove(2)],
        (user(ME), None),
        ConversationChange::Left { user_id: user(BOB) },
    );
    harness.message(
        SERVER,
        ServerMessage::Direct(DirectEvent::ConversationUpdated(update)),
    );
    assert!(harness.view().modal.is_none(), "bob left");

    let mut harness = in_group(ME);
    harness.intent(participant(ParticipantIntent::Remove(
        place(GROUP),
        user(BOB),
    )));
    let update = update_of(
        &our_group(ME),
        trio(),
        (user(BOB), None),
        ConversationChange::ManagerChanged,
    );
    harness.message(
        SERVER,
        ServerMessage::Direct(DirectEvent::ConversationUpdated(update)),
    );
    assert!(harness.view().modal.is_none(), "no longer the manager");
}

/// F380: the group removed under the question closes it.
#[test]
fn the_question_closes_with_its_group() {
    let mut harness = in_group(ME);
    harness.intent(participant(ParticipantIntent::Remove(
        place(GROUP),
        user(BOB),
    )));
    harness.message(
        SERVER,
        ServerMessage::Direct(DirectEvent::ConversationClosed {
            channel_id: place(GROUP),
        }),
    );
    assert!(harness.view().modal.is_none());
}

/// F379: a direct message has no group action in its header, nor a menu
/// on its participant.
#[test]
fn a_direct_message_has_nothing_of_a_group() {
    let mut harness = listed(vec![with_bob(2_000, false)]);
    open(&mut harness, BOB_PLACE);
    let view = harness.server_view();
    assert_eq!(view.chat().and_then(|chat| chat.group.clone()), None);
    assert!(
        view.members
            .members
            .iter()
            .all(|member| member.menu.is_none())
    );
}
