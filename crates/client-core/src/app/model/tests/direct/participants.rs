//! The participants of a group (F379, F380): the menu of a right click
//! that removes one, the header actions of a direct
//! message.

use disvoice_protocol::{ConversationChange, DirectEvent, ServerMessage};

use super::super::gesture_lines::{press, wait};
use super::super::{BOB, Harness, ME, user};
use super::groups::{GROUP, in_group, online, our_group, trio};
use super::{BOB_PLACE, SERVER, listed, open, place, with_bob};
use crate::app::intent::{DirectIntent, Intent, ParticipantIntent};
use crate::app::modal::Modal;
use crate::app::view::MemberMenuView;
use crate::state::conversations::fixtures::update_of;

const CARL: u64 = 3;

fn participant(action: ParticipantIntent) -> Intent {
    Intent::Direct(DirectIntent::Participant(action))
}

/// The menu of `id` in the right column, if it has one.
pub(in super::super) fn menu_of(harness: &Harness, id: u64) -> Option<MemberMenuView> {
    let view = harness.server_view();
    view.members
        .members
        .iter()
        .find(|member| member.user == user(id))
        .and_then(|member| member.menu.clone())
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
    assert_eq!(entry.label, "Retirer du groupe");
    assert_eq!(entry.hint, "Retirer bob du groupe");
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

/// F380, F570: once I no longer manage the group, or once it is gone, the
/// entry that waited goes with its menu, and its removal sends nothing.
#[test]
fn what_waited_goes_with_the_right_or_the_group() {
    let promoted = update_of(
        &our_group(ME),
        trio(),
        (user(BOB), None),
        ConversationChange::ManagerChanged,
    );
    let ends = [
        DirectEvent::ConversationUpdated(promoted),
        DirectEvent::ConversationClosed {
            channel_id: place(GROUP),
        },
    ];
    for end in ends {
        let mut harness = in_group(ME);
        let open = menu_of(&harness, BOB).unwrap().open;
        harness.intent(open);
        let entry = menu_of(&harness, BOB).unwrap().remove.expect("entry");
        press(&mut harness, &entry.target);
        harness.message(SERVER, ServerMessage::Direct(end));
        assert!(!harness.view().confirming);
        assert_eq!(harness.model.direct.participant_menu, None);
        wait(&mut harness, 500);
        assert!(press(&mut harness, &entry.target).is_empty());
        let action = ParticipantIntent::Remove(place(GROUP), user(BOB));
        assert!(harness.intent(participant(action)).is_empty());
    }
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
