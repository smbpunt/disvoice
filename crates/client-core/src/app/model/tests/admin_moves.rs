//! Order of the categories and of the channels (F581): where a drop and the
//! arrows of the keyboard take a row, the list changing meanwhile, and what is
//! in progress when a drag starts. What the server makes of the positions:
//! `tests/admin_moves.rs`.

use std::sync::Arc;
use std::time::Duration;

use crate::state::Role;
use disvoice_protocol::{CategoryId, ClientMessage, ErrorCode, Position};

use super::admin::{admin, request};
use super::admin_channels::{act, layout, rows};
use super::admin_page_escape::page;
use super::storage::{A, TestClock, panel};
use super::{ANNONCES, DISCUSSION, Harness, SALON, category as info, channel};
use crate::app::arming::ArmTarget;
use crate::app::command::{Command, Purpose};
use crate::app::inline_edit::EditTarget;
use crate::app::intent::{
    AdminChannelIntent, AdminIntent, AdminTab, AdminTarget, Arrow, Field, GestureIntent, Intent,
    PlaceSpot,
};
use crate::servers::{ConnectionStatus, RequestError, RetryCause, ServerEventKind};

const JEUX: u64 = 1;
const EMPTY: u64 = 2;

fn category(id: u64) -> AdminTarget {
    AdminTarget::Category(CategoryId::new(id).unwrap())
}

fn row(id: u64) -> AdminTarget {
    AdminTarget::Channel(channel(id))
}

/// A channel sent to this category, at this position.
fn to(id: u64, category: Option<u64>, position: u32) -> Option<ClientMessage> {
    Some(ClientMessage::MoveChannel {
        channel_id: channel(id),
        category_id: category.map(|id| CategoryId::new(id).unwrap()),
        position: Position(position),
        confirmed: None,
    })
}

fn category_to(id: u64, position: u32) -> Option<ClientMessage> {
    Some(ClientMessage::MoveCategory {
        category_id: CategoryId::new(id).unwrap(),
        position: Position(position),
    })
}

/// What a drop sends; the list shows a line there only if it sends something.
#[track_caller]
fn dropped(harness: &mut Harness, moved: AdminTarget, spot: PlaceSpot) -> Option<ClientMessage> {
    let line = panel(harness).channels.moves(moved, spot);
    let action = AdminIntent::Channels(AdminChannelIntent::Drop(moved, spot));
    let sent = admin(harness, action);
    assert_eq!(line, sent.is_some(), "{moved:?} {spot:?}");
    sent
}

fn pushed(harness: &mut Harness, moved: AdminTarget, arrow: Arrow) -> Option<ClientMessage> {
    let action = AdminIntent::Channels(AdminChannelIntent::Push(moved, arrow));
    admin(harness, action)
}

/// « annonces », outside any category; « Jeux »: « discussion », « salon »,
/// « 4 », « 5 »; « Vide »; « 8 »: « 6 ».
fn list() -> Harness {
    let mut harness = page(AdminTab::Channels);
    layout(&mut harness, |categories, channels| {
        let copy = |id, parent: u64| {
            let mut copy = channels[1].clone();
            copy.id = channel(id);
            copy.category_id = CategoryId::new(parent).ok();
            copy
        };
        let more = [copy(4, JEUX), copy(5, JEUX), copy(6, 8)];
        channels.extend(more);
        categories.push(info(8, "Huit"));
    });
    harness
}

/// F581: within its category, a channel goes up and down; the position does
/// not count it.
#[test]
fn a_channel_moves_within_its_category() {
    use PlaceSpot::{After, Before};
    let mut harness = list();
    let cases = [
        (5, Before(row(DISCUSSION)), to(5, Some(JEUX), 0)),
        (5, After(row(DISCUSSION)), to(5, Some(JEUX), 1)),
        (DISCUSSION, After(row(SALON)), to(DISCUSSION, Some(JEUX), 1)),
        (DISCUSSION, Before(row(5)), to(DISCUSSION, Some(JEUX), 2)),
        (DISCUSSION, After(row(5)), to(DISCUSSION, Some(JEUX), 3)),
        (
            DISCUSSION,
            Before(category(EMPTY)),
            to(DISCUSSION, Some(JEUX), 3),
        ),
        (5, After(category(JEUX)), to(5, Some(JEUX), 0)),
        // Its own place, from each side.
        (SALON, Before(row(SALON)), None),
        (SALON, After(row(SALON)), None),
        (SALON, After(row(DISCUSSION)), None),
        (SALON, Before(row(4)), None),
        (DISCUSSION, After(category(JEUX)), None),
        (5, Before(category(EMPTY)), None),
    ];
    for (id, spot, expected) in cases {
        assert_eq!(dropped(&mut harness, row(id), spot), expected, "{spot:?}");
    }
}

/// F581: to another category, an empty one, and out of any, even when nothing
/// is there yet.
#[test]
fn a_channel_changes_category() {
    use PlaceSpot::{After, Before, First, Last};
    let mut harness = list();
    let cases = [
        (6, Before(row(SALON)), to(6, Some(JEUX), 1)),
        (DISCUSSION, After(row(6)), to(DISCUSSION, Some(8), 1)),
        (
            DISCUSSION,
            After(category(EMPTY)),
            to(DISCUSSION, Some(EMPTY), 0),
        ),
        (6, After(category(EMPTY)), to(6, Some(EMPTY), 0)),
        // Over the next category is the end of the empty one.
        (6, Before(category(8)), to(6, Some(EMPTY), 0)),
        (SALON, Before(category(JEUX)), to(SALON, None, 1)),
        (SALON, First, to(SALON, None, 0)),
        (SALON, Last, to(SALON, Some(8), 1)),
        (ANNONCES, First, None),
        (6, Last, None),
    ];
    for (id, spot, expected) in cases {
        assert_eq!(dropped(&mut harness, row(id), spot), expected, "{spot:?}");
    }
    layout(&mut harness, |_, channels| {
        channels.retain(|info| info.category_id.is_some());
    });
    for spot in [First, Before(category(JEUX))] {
        let sent = dropped(&mut harness, row(SALON), spot);
        assert_eq!(sent, to(SALON, None, 0), "{spot:?}");
    }
}

/// F581: a category moves among the others, whatever row of theirs it is
/// dropped on; the channels outside any stay first.
#[test]
fn a_category_moves_with_its_channels() {
    use PlaceSpot::{After, Before, First, Last};
    let mut harness = list();
    let cases = [
        (8, Before(category(JEUX)), category_to(8, 0)),
        (8, Before(row(SALON)), category_to(8, 0)),
        (8, After(row(SALON)), category_to(8, 1)),
        (8, First, category_to(8, 0)),
        (8, Before(row(ANNONCES)), category_to(8, 0)),
        (JEUX, After(category(EMPTY)), category_to(JEUX, 1)),
        (JEUX, After(row(6)), category_to(JEUX, 2)),
        (JEUX, Last, category_to(JEUX, 2)),
        (JEUX, First, None),
        (JEUX, Before(category(EMPTY)), None),
        (JEUX, After(row(SALON)), None),
        (EMPTY, After(category(JEUX)), None),
        (8, Last, None),
    ];
    for (id, spot, expected) in cases {
        let sent = dropped(&mut harness, category(id), spot);
        assert_eq!(sent, expected, "{id} {spot:?}");
    }
}

/// F581: the arrows go from one category to the next, empty or not, and stop
/// at the ends.
#[test]
fn the_arrows_go_through_the_categories() {
    use Arrow::{Down, Up};
    let cases = [
        (SALON, Up, to(SALON, Some(JEUX), 0)),
        (SALON, Down, to(SALON, Some(JEUX), 2)),
        (DISCUSSION, Up, to(DISCUSSION, None, 1)),
        (5, Down, to(5, Some(EMPTY), 0)),
        (6, Up, to(6, Some(EMPTY), 0)),
        (6, Down, None),
        (ANNONCES, Up, None),
        (ANNONCES, Down, to(ANNONCES, Some(JEUX), 0)),
    ];
    for (id, arrow, expected) in cases {
        let sent = pushed(&mut list(), row(id), arrow);
        assert_eq!(sent, expected, "{id} {arrow:?}");
    }
    let cases = [
        (JEUX, Up, None),
        (JEUX, Down, category_to(JEUX, 1)),
        (EMPTY, Up, category_to(EMPTY, 0)),
        (8, Up, category_to(8, 1)),
        (8, Down, None),
    ];
    for (id, arrow, expected) in cases {
        let sent = pushed(&mut list(), category(id), arrow);
        assert_eq!(sent, expected, "{id} {arrow:?}");
    }
}

/// F581: a second press before the server answered the first one would start
/// from a place already left: it waits for the new list, or for a refusal.
#[test]
fn an_arrow_waits_for_the_move_before() {
    let mut harness = list();
    let push = |arrow| act(AdminChannelIntent::Push(row(SALON), arrow));
    assert!(request(&harness.intent(push(Arrow::Down))).is_some());
    for arrow in [Arrow::Down, Arrow::Up] {
        assert!(harness.intent(push(arrow)).is_empty(), "{arrow:?}");
    }
    let swap = |harness: &mut Harness| layout(harness, |_, channels| channels.swap(2, 3));
    swap(&mut harness);
    swap(&mut harness);
    // The first list again: nothing is awaited any more.
    let sent = harness.intent(push(Arrow::Down));
    let [Command::Request { purpose, .. }] = &sent[..] else {
        panic!("one move expected, got {sent:?}");
    };
    assert!(request(&sent).is_some());
    let refused = RequestError::Rejected(ErrorCode::NotFound);
    let purpose = purpose.clone();
    let model = &mut harness.model;
    model.request_answered(A, purpose, Err(refused), &harness.states);
    assert!(request(&harness.intent(push(Arrow::Down))).is_some());
}

/// F581: another admin changes the list during the gesture: the place is that
/// of the list when the row is let go.
#[test]
fn the_place_is_that_of_the_list_when_let_go() {
    let mut harness = list();
    let spot = PlaceSpot::After(row(SALON));
    let sent = dropped(&mut harness, row(DISCUSSION), spot);
    assert_eq!(sent, to(DISCUSSION, Some(JEUX), 1));
    layout(&mut harness, |_, channels| {
        let salon = channels.iter().position(|info| info.id == channel(SALON));
        let mut salon = channels.remove(salon.unwrap());
        salon.category_id = CategoryId::new(8).ok();
        channels.push(salon);
    });
    let sent = dropped(&mut harness, row(DISCUSSION), spot);
    assert_eq!(sent, to(DISCUSSION, Some(8), 2), "it followed the row");
    // What was under the pointer, then what is dragged, is deleted.
    for gone in [SALON, DISCUSSION] {
        layout(&mut harness, |_, channels| {
            channels.retain(|info| info.id != channel(gone));
        });
        assert_eq!(dropped(&mut harness, row(DISCUSSION), spot), None);
        assert!(panel(&harness).error.is_none());
    }
    layout(&mut harness, |categories, _| categories.clear());
    let spot = PlaceSpot::Last;
    assert_eq!(dropped(&mut harness, category(JEUX), spot), None);
}

/// F569, F581: what waits for its second press waits no more once a row is
/// dragged, nor once an arrow moves one.
#[test]
fn a_move_gives_up_the_trash_that_waits() {
    let mut harness = list();
    harness.model.storage.clock = Arc::new(TestClock::stopped());
    let armed = |harness: &Harness| {
        let view = panel(harness);
        rows(&view).iter().any(|row| row.delete.armed)
    };
    let push = AdminChannelIntent::Push(row(SALON), Arrow::Up);
    for (action, sends) in [(AdminChannelIntent::Lift, false), (push, true)] {
        let arm = GestureIntent::Arm(ArmTarget::Place(A, row(SALON)));
        harness.intent(Intent::Gesture(arm));
        assert!(armed(&harness));
        let commands = harness.intent(act(action));
        assert_eq!(request(&commands).is_some(), sends);
        assert!(!armed(&harness));
    }
}

/// F568, F581: a name being changed is saved by the press on a handle; the
/// move leaves even if its answer is still awaited.
#[test]
fn a_name_in_progress_is_saved_before_the_move() {
    let mut harness = list();
    let target = EditTarget::Place(A, row(SALON));
    harness.intent(Intent::Gesture(GestureIntent::EditName(target.clone())));
    harness.intent(Intent::Edit(Field::Rename, "raid".into()));
    let saved = harness.intent(Intent::Gesture(GestureIntent::LeaveName(target)));
    assert!(matches!(
        saved.as_slice(),
        [Command::Request {
            purpose: Purpose::Rename(..),
            ..
        }]
    ));
    assert!(harness.intent(act(AdminChannelIntent::Lift)).is_empty());
    let sent = dropped(&mut harness, row(SALON), PlaceSpot::First);
    assert_eq!(sent, to(SALON, None, 0));
}

/// F579: nothing moves while the server is away, nor from a member.
#[test]
fn nothing_moves_without_the_server_or_the_right() {
    let drop = || act(AdminChannelIntent::Drop(row(SALON), PlaceSpot::First));
    let mut harness = list();
    let lost = ConnectionStatus::Reconnecting {
        attempt: 1,
        retry_in: Duration::from_secs(1),
        cause: RetryCause::Lost,
    };
    harness.event(A, ServerEventKind::Status(lost));
    assert!(harness.intent(drop()).is_empty());
    let mut member = Harness::new();
    member.connect(1, "Alpha", Role::Member);
    assert!(member.intent(drop()).is_empty());
}
