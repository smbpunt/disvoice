//! F541, F542: what a new table removes, and what it judges next. The
//! launches and the tables come in the same queue: a launch is judged by the
//! last table before it.

use disvoice_protocol::{ChannelAction, ErrorCode};

use super::*;
use crate::rights::fixtures::EVERYONE;
use crate::rights::playback::{LaunchLost, LaunchRefusal};
use crate::server_info::Layout;

const ALL: &[u64] = &[EVERYONE];
const ADMINS: &[u64] = &[];

/// Table where Bob is an admin, channel 1 lets these people launch.
fn table(revision: u64, launch: &[u64]) -> std::sync::Arc<crate::rights::RightsTable> {
    let roles = [(ALICE, Rank::Member), (BOB, Rank::Admin)];
    let own = fixtures::lists(&[(ChannelAction::Launch, launch)]);
    let layout = fixtures::open_layout(vec![fixtures::channel(1, ChannelType::Voice, own)]);
    table_of(revision, &roles, layout)
}

fn requesters(playbacks: &Playbacks) -> Vec<UserId> {
    let mut found: Vec<_> = playbacks.launched().map(|one| one.requester).collect();
    found.sort();
    found
}

/// Alice and Bob each launched in channel 1. The right taken from the members
/// removes the entry of Alice, seated or not, and refuses the next; an older
/// table gives nothing back.
#[test]
fn a_lost_right_removes_the_entry_and_refuses_the_next() {
    let mut playbacks = alice_launched();
    playbacks.add(new_entry(BOB, 1), s(0)).unwrap();
    playbacks.follow(table(3, ADMINS), s(1));
    assert_eq!(requesters(&playbacks), [user(BOB)]);
    playbacks.follow(table(2, ALL), s(1));
    let late = playbacks.add_playlist(vec![new_entry(ALICE, 1)], s(1));
    let refused = LaunchLost::Refused(LaunchRefusal::Forbidden);
    assert_eq!(late.unwrap_err(), AddRefusal::NotAllowed(refused));
    playbacks.follow(table(4, ALL), s(2));
    let again = playbacks.add_playlist(vec![new_entry(ALICE, 1)], s(2));
    assert!(again.is_ok());
}

/// A channel gone, or an identity that the table does not know, has no right:
/// nothing plays, nothing is launched, nothing is controlled.
#[test]
fn nothing_remains_without_channel_or_identity() {
    let mut playbacks = alice_launched();
    let nobody = table_of(2, &[], table(1, ALL).channels().layout().clone());
    playbacks.follow(nobody, s(1));
    assert_eq!(requesters(&playbacks), []);
    let clear = Order::Clear(videos_of(1));
    let refused = playbacks.asker(who(ALICE), &clear);
    assert_eq!(refused.unwrap_err(), ErrorCode::Forbidden);

    let mut playbacks = alice_launched();
    let roles = [(ALICE, Rank::Admin)];
    playbacks.follow(table_of(2, &roles, Layout::default()), s(1));
    assert_eq!(requesters(&playbacks), []);
    let late = playbacks.add_playlist(vec![new_entry(ALICE, 1)], s(1));
    let gone = AddRefusal::NotAllowed(LaunchLost::NoChannel);
    assert_eq!(late.unwrap_err(), gone);
    let refused = playbacks.asker(who(ALICE), &clear);
    assert_eq!(refused.unwrap_err(), ErrorCode::NotFound);
}

/// Table where alice and carol are members, and channel 1 is seen by these
/// people.
fn seen_by(revision: u64, view: &[u64]) -> std::sync::Arc<crate::rights::RightsTable> {
    let roles = [(ALICE, Rank::Member), (CAROL, Rank::Member)];
    let own = fixtures::lists(&[(ChannelAction::View, view)]);
    let layout = fixtures::open_layout(vec![fixtures::channel(1, ChannelType::Voice, own)]);
    table_of(revision, &roles, layout)
}

/// F607, X200: whoever no longer sees the channel loses what they launched
/// there, what plays included, before the voice says that they left; their seat
/// counts for nothing any more.
#[test]
fn a_hidden_channel_removes_what_was_launched() {
    let mut playbacks = alice_launched();
    playbacks.follow(seen_by(2, ADMINS), s(1));
    assert_eq!(requesters(&playbacks), []);
    playbacks.follow(seen_by(3, ALL), s(2));
    let again = playbacks.add_playlist(vec![new_entry(ALICE, 1)], s(2));
    assert!(again.is_ok(), "never said to have left");
}

/// X200: what someone launched stays when they go, and is judged on their roles
/// alone once they are gone.
#[test]
fn what_someone_gone_launched_follows_their_roles() {
    let mut playbacks = alice_launched();
    playbacks.left(user(ALICE), s(1));
    playbacks.follow(table(2, ALL), s(1));
    assert_eq!(requesters(&playbacks), [user(ALICE)]);
    playbacks.follow(table(3, ADMINS), s(2));
    assert_eq!(requesters(&playbacks), []);
}

/// F110, X198, X200: a guest launches as their roles say, in a channel that they
/// do not see; gone from there, they no longer reach it: nor what they launched.
#[test]
fn what_a_guest_launched_leaves_with_them() {
    let mut playbacks = open_playbacks();
    playbacks.follow(seen_by(2, ADMINS), s(0));
    for id in [ALICE, CAROL] {
        playbacks.seated(who(id), (channel(1), true), s(0));
        playbacks.add(new_entry(id, 1), s(0)).unwrap();
    }
    playbacks.follow(seen_by(3, ADMINS), s(1));
    assert_eq!(requesters(&playbacks), [user(ALICE), user(CAROL)]);
    playbacks.left(user(ALICE), s(2));
    assert_eq!(requesters(&playbacks), [user(CAROL)]);
}
