//! Who receives a full state after a change, and what else follows it.

use disvoice_protocol::{ChannelAction, ChannelType, Retention, ServerRight};

use super::*;
use crate::channel_settings::fixtures::{channel, lists, open_layout, reserved};
use crate::channel_settings::{Inherited, OwnSettings};
use crate::rights::fixtures::{MEMBER, Rank, roles_of};
use crate::server_info::Layout;

fn access(ranks: &[(u64, Rank)], layout: Layout) -> Access {
    let roles = Arc::new(roles_of(ranks));
    let channels = Arc::new(Channels::new(layout, &roles));
    Access { roles, channels }
}

/// A member (1), an admin (2) and a visitor (3).
const RANKS: [(u64, Rank); 3] = [(1, Rank::Member), (2, Rank::Admin), (3, Rank::Visitor)];

fn layout(channels: Vec<OwnSettings>) -> Layout {
    let channels = (1..).zip(channels);
    let channels = channels.map(|(id, own)| channel(id, ChannelType::Text, own));
    open_layout(channels.collect())
}

fn change(before: Vec<OwnSettings>, after: Vec<OwnSettings>) -> Change {
    Change {
        before: access(&RANKS, layout(before)),
        after: access(&RANKS, layout(after)),
    }
}

/// Which of the three receive a full state.
fn told(change: &Change) -> [bool; 3] {
    [1, 2, 3].map(|user| change.calls_for_state(UserId::new(user).unwrap()))
}

#[test]
fn only_a_channel_made_visible_is_a_gain() {
    let public = OwnSettings::default;
    assert_eq!(
        told(&change(vec![reserved()], vec![public()])),
        [true, false, true]
    );
    assert_eq!(told(&change(vec![public()], vec![reserved()])), [false; 3]);
    let members = lists(&[(ChannelAction::View, &[MEMBER])]);
    assert_eq!(
        told(&change(vec![reserved()], vec![members])),
        [true, false, false]
    );
    // A created channel arrives through `layout_changed`, without full state.
    let created = change(vec![reserved()], vec![reserved(), public()]);
    assert_eq!(told(&created), [false; 3]);
    // What may be done there changes nothing of what is known.
    let write = lists(&[(ChannelAction::Write, &[])]);
    assert_eq!(told(&change(vec![public()], vec![write])), [false; 3]);
}

/// A role that gives one more right, and one that shows one more channel.
#[test]
fn whoever_has_other_rights_receives_a_state() {
    let members = || layout(vec![lists(&[(ChannelAction::View, &[MEMBER])])]);
    let before = access(&RANKS, members());
    let given = |rank| Change {
        before: before.clone(),
        after: access(&[RANKS[0], RANKS[1], (3, rank)], members()),
    };
    assert_eq!(told(&given(Rank::Member)), [false, false, true]);
    let gifs = Rank::With(ServerRight::ManageGifs);
    assert_eq!(told(&given(gifs)), [false, false, true]);
    assert_eq!(told(&given(Rank::Visitor)), [false; 3]);
    let unknown = UserId::new(9).unwrap();
    assert!(!given(Rank::Member).calls_for_state(unknown));
}

/// F613: whatever changes how long a channel keeps its messages, a default or
/// its own, is acted upon; a created channel holds nothing yet.
#[test]
fn a_new_retention_is_seen_wherever_it_is_set() {
    let public = OwnSettings::default;
    let week = || OwnSettings {
        keep_messages: Inherited::Own(Retention::Days7),
        ..OwnSettings::default()
    };
    assert!(change(vec![public()], vec![week()]).changes_retention());
    assert!(change(vec![week()], vec![public()]).changes_retention());
    assert!(!change(vec![public()], vec![reserved()]).changes_retention());
    assert!(!change(vec![], vec![week()]).changes_retention());
    let mut followed = change(vec![public()], vec![public()]);
    assert!(!followed.changes_retention());
    let mut weekly = layout(vec![public()]);
    weekly.defaults.keep_files = Retention::Days7;
    followed.after = access(&RANKS, weekly);
    assert!(followed.changes_retention());
    assert!(!followed.deletes_channels());
    assert!(change(vec![public()], vec![]).deletes_channels());
}
