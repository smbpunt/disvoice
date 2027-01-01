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
