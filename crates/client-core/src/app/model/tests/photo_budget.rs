//! The budget of the profile pictures (F300): 16 MiB of encoded bytes for
//! all servers, served in the order of the screen; beyond it, initials.
//! A member becomes visible by the thread's scrolling, or by their card:
//! their picture comes, the least important leaves; nothing loops.

use std::sync::Arc;

use crate::state::Role;
use disvoice_protocol::{History, HistoryState, Nickname, OnlineUser, ServerMessage, Status};

use super::member_card::{card, open_card};
use super::photos::{SERVER, arrive, avatar, fetches, key, picture};
use super::pins::page;
use super::{ANNONCES, Harness, channel, message, message_id, user};
use crate::app::command::Command;
use crate::app::intent::{FilesIntent, Intent, MemberCardIntent, PictureIntent};
use crate::files::photos::BUDGET_BYTES;

/// Members online beyond me and bob, "m010" to "m109".
pub(super) const FIRST: u64 = 10;
pub(super) const LAST: u64 = 109;
/// Weight of each picture: 200 KiB.
const WEIGHT: usize = 200 << 10;

/// A PNG padded to [`WEIGHT`]: its header is all that is judged.
pub(super) fn heavy() -> Arc<[u8]> {
    let mut bytes = picture(8, 8).to_vec();
    bytes.resize(WEIGHT, 0);
    bytes.into()
}

/// Every picture asked for arrives in turn, and those asked for then,
/// until no more is asked; all of them, in the order asked.
pub(super) fn arrive_all(harness: &mut Harness, mut waiting: Vec<String>) -> Vec<String> {
    let mut asked = Vec::new();
    while !waiting.is_empty() {
        let id = waiting.remove(0);
        asked.push(id.clone());
        waiting.extend(fetches(&arrive(harness, &id, heavy())));
    }
    asked
}

/// "Un" displayed on "annonces", 100 members online with a picture, a
/// thread of 60 messages of bob, the oldest from "m109". The pictures
/// asked for, all arrived.
pub(super) fn crowded() -> (Harness, Vec<String>) {
    let (mut harness, asked) = crowding();
    let asked = arrive_all(&mut harness, asked);
    (harness, asked)
}

/// [`crowded`] before any picture arrives: those asked for.
pub(super) fn crowding() -> (Harness, Vec<String>) {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Member);
    let mut asked = Vec::new();
    for id in FIRST..=LAST {
        let joined = OnlineUser {
            user_id: user(id),
            nickname: Nickname::new(format!("m{id:03}")).unwrap(),
            standing: crate::state::role::fixtures::standing(Role::Member),
            status: Status::Online,
            avatar: Some(avatar(&format!("a{id}"))),
        };
        asked.extend(fetches(
            &harness.message(SERVER, ServerMessage::UserConnected { user: joined }),
        ));
    }
    let mut history = page(ANNONCES, (1, 60), HistoryState::Complete);
    if let ServerMessage::History(History { messages, .. }) = &mut history {
        let oldest = messages.iter_mut().find(|m| m.id == message_id(1)).unwrap();
        *oldest = message(1, ANNONCES, LAST);
        oldest.author_avatar = Some(avatar(&format!("a{LAST}")));
    }
    asked.extend(fetches(&harness.message(SERVER, history)));
    (harness, asked)
}

pub(super) fn rows(ids: &[u64]) -> Intent {
    let rows = ids.iter().map(|id| message_id(*id)).collect();
    let channel = channel(ANNONCES);
    Intent::Files(FilesIntent::Pictures(PictureIntent::Rows { channel, rows }))
}

pub(super) fn kept(harness: &Harness) -> usize {
    harness.model.files.photos.kept_bytes()
}

/// The budget holds 81 pictures of 200 KiB: the first of the members
/// column, by name, in that order, two at a time; the others stay in
/// initials, each asked once.
#[test]
fn the_column_is_served_in_its_order_within_the_budget() {
    let (harness, asked) = crowded();
    let fits = BUDGET_BYTES / WEIGHT;
    let expected: Vec<String> = (FIRST..FIRST + fits as u64)
        .map(|id| format!("a{id}"))
        .collect();
    assert_eq!(asked, expected);
    assert!(kept(&harness) <= BUDGET_BYTES);
    let members = harness.server_view().members.members;
    let last = members.iter().find(|m| m.user == user(LAST)).unwrap();
    assert_eq!(last.photo, None, "beyond the budget: initials");
}

/// The thread scrolled up to the message of "m109": its picture comes
/// before the column's, the last of the column leaves; the same rows
/// again ask nothing.
#[test]
fn an_author_scrolled_into_view_comes_first() {
    let (mut harness, _) = crowded();
    let asked = fetches(&harness.intent(rows(&[1, 2, 3])));
    assert_eq!(asked, [format!("a{LAST}")]);
    assert!(arrive_all(&mut harness, asked).len() == 1);
    assert!(kept(&harness) <= BUDGET_BYTES);
    let chat = harness.server_view().chat().cloned().unwrap();
    let first = chat
        .messages
        .iter()
        .find(|m| m.id == message_id(1))
        .unwrap();
    assert_eq!(first.author_photo, Some(key(&format!("a{LAST}"))));
    for _ in 0..3 {
        assert!(fetches(&harness.intent(rows(&[1, 2, 3]))).is_empty());
        assert!(fetches(&harness.model.settle_photos(&harness.states)).is_empty());
    }
}

/// The card of a member beyond the budget shows their picture; closed,
/// it leaves when the column's needs the room, and nothing is asked
/// again in a loop.
#[test]
fn the_card_of_a_member_beyond_the_budget() {
    let (mut harness, _) = crowded();
    let fits = (BUDGET_BYTES / WEIGHT) as u64;
    let commands: Vec<Command> = harness.intent(open_card(LAST - 1));
    let asked = fetches(&commands);
    assert_eq!(asked, [format!("a{}", LAST - 1)]);
    arrive_all(&mut harness, asked);
    assert_eq!(card(&harness).photo, Some(key(&format!("a{}", LAST - 1))));
    assert!(kept(&harness) <= BUDGET_BYTES);
    // The card's picture took the room of the column's last: closed,
    // that one comes back, once.
    let closed = harness.intent(Intent::MemberCard(MemberCardIntent::Close));
    let back = format!("a{}", FIRST + fits - 1);
    assert_eq!(fetches(&closed), std::slice::from_ref(&back));
    arrive_all(&mut harness, vec![back]);
    for _ in 0..3 {
        assert!(fetches(&harness.model.settle_photos(&harness.states)).is_empty());
        assert!(fetches(&harness.intent(rows(&[50, 51]))).is_empty());
    }
    assert!(kept(&harness) <= BUDGET_BYTES);
}
