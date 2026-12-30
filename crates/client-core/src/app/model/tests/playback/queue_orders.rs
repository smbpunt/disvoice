//! Buttons of a whole queue, and its order (F562): who has which, what they
//! send, and what they send no more once the queue has changed.

use disvoice_protocol::{PlaybackAction, PlaybackQueueChange};

use super::super::DISCUSSION;
use super::super::alerts::role;
use super::super::storage::advance;
use super::commands::queued;
use super::*;
use crate::app::arming::ArmTarget;
use crate::app::intent::{GestureIntent, PlaybackOrder, QueueOrder};
use crate::app::playback::DropSide;
use crate::app::view::{ConfirmView, QueueView, SideView, queue_drop_side};
use crate::desktop::MotionPreference;

const MUSIC: PlaybackMedia = PlaybackMedia::Music;
const VIDEO: PlaybackMedia = PlaybackMedia::Video;

/// Bob's music 7 plays, and `waiting` waits: number and who asked for it. Its
/// queue is open.
fn opened(role: Role, waiting: &[(u64, u64)]) -> Rig {
    let mut rig = Rig::new(role);
    rig.music(7, PlaybackState::Playing);
    let items: Vec<_> = waiting
        .iter()
        .map(|(id, by)| item(*id, MUSIC, *by))
        .collect();
    queued(&mut rig, &items);
    order(&mut rig, PlaybackOrder::OpenQueue(MUSIC));
    rig.sent.clear();
    rig
}

fn order(rig: &mut Rig, order: PlaybackOrder) {
    rig.intent(Intent::PlaybackOrder(A, channel(SALON), order));
}

fn whole(rig: &mut Rig, asked: QueueOrder) {
    order(rig, PlaybackOrder::Whole(MUSIC, asked));
}

fn queue(rig: &Rig) -> QueueView {
    match rig.harness.server_view().side {
        SideView::Queue(queue) => *queue,
        other => panic!("queue expected, got {other:?}"),
    }
}

/// The queue on screen, if it is.
pub(in super::super) fn shown(harness: &Harness) -> Option<QueueView> {
    match harness.server_view().side {
        SideView::Queue(queue) => Some(*queue),
        _ => None,
    }
}

/// An admin, Bob's music that waits.
pub(in super::super) fn with_a_queue() -> Harness {
    opened(Role::Admin, &[(8, BOB)]).harness
}

/// The buttons, from left to right.
fn labels(rig: &Rig) -> Vec<String> {
    let buttons = queue(rig).buttons;
    let once = |button: Option<(String, Intent)>| button.map(|(label, _)| label);
    let twice = |button: Option<ConfirmView>| button.map(|view| view.label);
    let all = [
        once(buttons.next),
        twice(buttons.clear),
        once(buttons.clear_mine),
        twice(buttons.stop),
    ];
    all.into_iter().flatten().collect()
}

fn click(rig: &mut Rig, label: &str) {
    let buttons = queue(rig).buttons;
    let once = [buttons.next, buttons.clear_mine].into_iter().flatten();
    let twice = [buttons.clear, buttons.stop].into_iter().flatten();
    let arm = |view: ConfirmView| {
        let press = Intent::Gesture(GestureIntent::Arm(view.target));
        (view.label, press)
    };
    let found = once
        .chain(twice.map(arm))
        .find(|(text, _)| text.as_str() == label);
    rig.intent(found.unwrap_or_else(|| panic!("no {label}")).1);
}

/// Long enough for the next click not to be that of a double click.
fn wait(rig: &mut Rig) {
    advance(&mut rig.harness, Duration::from_secs(1));
}

fn cleared(media: PlaybackMedia) -> PlaybackRequest {
    let channel_id = channel(SALON);
    PlaybackRequest::ClearPlaybackQueue { channel_id, media }
}

fn changed(rig: &mut Rig, change: PlaybackQueueChange) {
    rig.told(PlaybackEvent::PlaybackQueueChanged {
        channel_id: channel(SALON),
        media: MUSIC,
        change,
    });
}

fn drag(rig: &mut Rig, entry: u64, onto: u64) {
    let dropped = queue(rig).id.dropped(entry_id(entry), entry_id(onto));
    rig.intent(dropped);
}

fn moved(entry: u64, before: Option<u64>) -> PlaybackRequest {
    PlaybackRequest::MovePlaybackEntry {
        entry_id: entry_id(entry),
        before: before.map(entry_id),
    }
}

/// F562: an admin empties and stops, a member takes their own out, and nothing
/// is offered that would do nothing.
#[test]
fn the_buttons_depend_on_the_role() {
    let rig = opened(Role::Admin, &[(8, BOB)]);
    assert_eq!(labels(&rig), ["Vider la file", "Tout arrêter"]);
    assert!(queue(&rig).movable);
    let rig = opened(Role::Admin, &[]);
    assert_eq!(labels(&rig), ["Tout arrêter"], "nothing waits");
    let rig = opened(Role::Member, &[(8, BOB), (9, ME)]);
    assert_eq!(labels(&rig), ["Retirer mes demandes"]);
    assert!(!queue(&rig).movable);
    let rig = opened(Role::Member, &[(8, BOB)]);
    assert_eq!(labels(&rig), [""; 0], "none is mine");
}

/// F567: the open queue follows the setting of the system, both ways.
#[test]
fn the_queue_says_which_animations_the_system_asks_for() {
    let mut rig = opened(Role::Member, &[(8, BOB)]);
    assert_eq!(queue(&rig).motion, MotionPreference::Full);
    for motion in [MotionPreference::Reduced, MotionPreference::Full] {
        rig.harness.model.desktop.motion = motion;
        assert_eq!(queue(&rig).motion, motion);
    }
}

/// F562: « Suivant » is over the queue with what plays; when the call view
/// already has it, the queue has its own, for whoever controls.
#[test]
fn next_is_in_the_queue_when_nothing_over_it_has_it() {
    let rig = opened(Role::Admin, &[]);
    assert!(queue(&rig).music.unwrap().controls.is_some());
    for (role, requester, offered) in [
        (Role::Admin, BOB, true),
        (Role::Member, ME, true),
        (Role::Member, BOB, false),
    ] {
        let mut rig = Rig::new(role);
        let video = item(7, VIDEO, requester);
        rig.changed(Some(current(video, PlaybackState::Playing, 0)));
        order(&mut rig, PlaybackOrder::OpenQueue(VIDEO));
        assert_eq!(queue(&rig).banner, None, "the call has it");
        let name = format!("{role:?} {requester}");
        assert_eq!(queue(&rig).buttons.next.is_some(), offered, "{name}");
        if offered {
            rig.sent.clear();
            click(&mut rig, "Suivant");
            let skip = PlaybackRequest::ControlPlayback {
                entry_id: entry_id(7),
                action: PlaybackAction::Skip,
            };
            assert_eq!(rig.sent, [skip], "{name}");
        }
        rig.intent(Intent::SelectChannel(channel(DISCUSSION)));
        assert!(queue(&rig).banner.is_some());
        assert_eq!(queue(&rig).buttons.next, None, "{name}: over it");
    }
}

/// F562, F570: « Vider la file » and « Tout arrêter » take two presses, each
/// on its own queue; « Retirer mes demandes » takes one (D59).
#[test]
fn emptying_and_stopping_take_two_presses() {
    let (channel_id, media) = (channel(SALON), MUSIC);
    let stop = PlaybackRequest::StopPlayback { channel_id, media };
    for (label, expected) in [("Vider la file", cleared(MUSIC)), ("Tout arrêter", stop)] {
        let mut rig = opened(Role::Admin, &[(8, BOB)]);
        click(&mut rig, label);
        assert_eq!(rig.sent, []);
        wait(&mut rig);
        click(&mut rig, label);
        assert_eq!(rig.sent, [expected]);
    }

    let mut rig = opened(Role::Member, &[(8, ME)]);
    click(&mut rig, "Retirer mes demandes");
    assert_eq!(rig.sent, [cleared(MUSIC)]);
}

/// A double click is one, whatever comes under the pointer after the first:
/// the row that moved up, or the button that takes
/// the place of « Suivant ».
#[test]
fn a_double_click_presses_one_button() {
    let mut rig = opened(Role::Admin, &[(8, BOB)]);
    let remove = PlaybackOrder::Remove(MUSIC, entry_id(8));
    click(&mut rig, "Vider la file");
    click(&mut rig, "Vider la file");
    assert_eq!(rig.sent, []);
    wait(&mut rig);
    click(&mut rig, "Vider la file");
    order(&mut rig, remove);
    assert_eq!(rig.sent.len(), 1, "the row under the pointer stays");
    wait(&mut rig);
    order(&mut rig, remove);
    assert_eq!(rig.sent.len(), 2);

    let mut rig = opened(Role::Member, &[(8, ME)]);
    order(&mut rig, PlaybackOrder::Skip(MUSIC, entry_id(7)));
    rig.sent.clear();
    click(&mut rig, "Retirer mes demandes");
    assert_eq!(rig.sent, []);
}

/// F569: what waits goes with what it is about.
#[test]
fn what_waits_goes_with_its_queue() {
    type End = fn(&mut Rig);
    let ends: [(&str, End); 5] = [
        ("empty", |rig| queued(rig, &[])),
        ("over", |rig| rig.told(ended(SALON, MUSIC))),
        ("demoted", |rig| rig.message(role(ME, Role::Member))),
        ("closed", |rig| order(rig, PlaybackOrder::CloseQueue)),
        ("another", |rig| {
            order(rig, PlaybackOrder::OpenQueue(VIDEO));
        }),
    ];
    for (name, end) in ends {
        let mut rig = opened(Role::Admin, &[(8, BOB)]);
        click(&mut rig, "Vider la file");
        end(&mut rig);
        assert!(!rig.harness.view().confirming, "{name}");
        wait(&mut rig);
        rig.sent.clear();
        let target = ArmTarget::Queue(A, channel(SALON), MUSIC);
        rig.intent(Intent::Gesture(GestureIntent::Arm(target)));
        assert_eq!(rig.sent, [], "{name}");
        assert!(!rig.harness.view().confirming, "{name}");
    }
}

/// F562: what is not theirs is not sent, whatever is clicked.
#[test]
fn a_member_changes_neither_the_order_nor_the_queue_of_others() {
    let mut rig = opened(Role::Member, &[(8, ME), (9, ME)]);
    drag(&mut rig, 9, 8);
    whole(&mut rig, QueueOrder::Clear);
    whole(&mut rig, QueueOrder::Stop);
    assert_eq!(rig.sent, []);
    // Made an admin while the old button is clicked: it would empty it all.
    rig.message(role(ME, Role::Admin));
    whole(&mut rig, QueueOrder::ClearMine);
    assert_eq!(rig.sent, []);
}

/// F562: from the last rank to the first, and back, in one gesture.
#[test]
fn a_row_goes_from_one_end_to_the_other_in_one_gesture() {
    // One plays, 199 wait: the 200 of a queue.
    let all: Vec<_> = (8..207).map(|id| (id, BOB)).collect();
    let mut rig = opened(Role::Admin, &all);
    let shown = queue(&rig);
    assert_eq!((shown.items.len(), shown.items[198].number), (199, 199));
    drag(&mut rig, 206, 8);
    drag(&mut rig, 8, 206);
    drag(&mut rig, 8, 10);
    let expected = [moved(206, Some(8)), moved(8, None), moved(8, Some(11))];
    assert_eq!(rig.sent, expected);
}

/// F562: neither what plays, nor what is gone, moves or is a place.
#[test]
fn what_no_longer_waits_does_not_move() {
    let mut rig = opened(Role::Admin, &[(8, BOB), (9, BOB)]);
    for (entry, onto) in [(7, 8), (8, 7), (5, 8), (8, 5), (8, 8)] {
        drag(&mut rig, entry, onto);
        let side = queue_drop_side(&queue(&rig).items, entry_id(entry), entry_id(onto));
        assert_eq!((rig.sent.len(), side), (0, None), "{entry} on {onto}");
    }
}

/// F562: the queue changes while a row is dragged: the drop holds for the items
/// that were under the pointer, wherever they are now.
#[test]
fn the_queue_changes_during_the_gesture() {
    let mut rig = opened(Role::Admin, &[(8, BOB), (9, BOB), (10, BOB), (11, BOB)]);
    // Taken at the bottom, for the place of 9.
    let dropped = queue(&rig).id.dropped(entry_id(11), entry_id(9));
    let side = |rig: &Rig| queue_drop_side(&queue(rig).items, entry_id(11), entry_id(9));
    assert_eq!(side(&rig), Some(DropSide::Before));
    let id = entry_id;
    changed(
        &mut rig,
        PlaybackQueueChange::Removed {
            entry_ids: disvoice_protocol::RemovedEntries::new(vec![id(8)]).unwrap(),
        },
    );
    assert_eq!(side(&rig), Some(DropSide::Before));
    rig.intent(dropped.clone());
    assert_eq!(rig.sent, [moved(11, Some(9))]);
    // Someone put it first meanwhile: it goes down.
    rig.sent.clear();
    let to_first = PlaybackQueueChange::Moved {
        entry_id: id(11),
        before: Some(id(9)),
    };
    changed(&mut rig, to_first);
    assert_eq!(side(&rig), Some(DropSide::After));
    rig.intent(dropped.clone());
    assert_eq!(rig.sent, [moved(11, Some(10))]);
    // Its turn came: it plays.
    rig.sent.clear();
    queued(&mut rig, &[item(9, MUSIC, BOB), item(10, MUSIC, BOB)]);
    rig.music(11, PlaybackState::Playing);
    rig.intent(dropped);
    assert_eq!(rig.sent, []);
}
