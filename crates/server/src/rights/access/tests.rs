//! Who gains and who loses an access, in pure logic.

use disvoice_protocol::ChannelType;

use super::*;
use crate::channel_settings::OwnSettings;
use crate::channel_settings::fixtures::{channel, open_layout, reserved};
use crate::rights::fixtures::{Rank, roles_of};
use crate::rights::{Channels, Roles};

const ADMIN: u64 = 1;
const MEMBER: u64 = 2;
/// Open to everyone.
const OPEN: u64 = 10;
/// Reserved to the admins.
const RESERVED: u64 = 11;

fn access(channel: u64, user: u64) -> (ChannelId, UserId) {
    (ChannelId::new(channel).unwrap(), UserId::new(user).unwrap())
}

/// An admin and a member, and both channels.
fn rights() -> (Roles, Channels) {
    let roles = roles_of(&[(ADMIN, Rank::Admin), (MEMBER, Rank::Member)]);
    let layout = open_layout(vec![
        channel(OPEN, ChannelType::Text, OwnSettings::default()),
        channel(RESERVED, ChannelType::Voice, reserved()),
    ]);
    let channels = Channels::new(layout, &roles);
    (roles, channels)
}

fn change(from: &Accesses, banned: &[u64]) -> AccessChange {
    let (roles, channels) = rights();
    let sight = Sight {
        roles: &roles,
        channels: &channels,
    };
    let banned = banned.iter().map(|user| UserId::new(*user).unwrap());
    from.change_to(sight, &banned.collect())
}

/// Everyone who sees a channel gains it, the text and the voice alike, and
/// nobody else: no floor for a member in a reserved channel, where they may be
/// the guest of its voice.
#[test]
fn those_who_see_a_channel_gain_it() {
    let gained = change(&Accesses::default(), &[]).gained;
    let expected = [
        access(OPEN, ADMIN),
        access(OPEN, MEMBER),
        access(RESERVED, ADMIN),
    ];
    assert_eq!(gained, expected);
}

/// A floor that stays is never touched; one of a channel that is gone, or no
/// longer seen, is lost.
#[test]
fn a_floor_stays_as_long_as_the_channel_is_seen() {
    let (kept, gone, closed) = (
        access(OPEN, MEMBER),
        access(99, MEMBER),
        access(RESERVED, MEMBER),
    );
    let before = Accesses::of([kept, gone, closed].map(|access| (access, HistoryFloor::new(5))));
    let change = change(&before, &[]);
    assert_eq!(
        change.gained,
        [access(OPEN, ADMIN), access(RESERVED, ADMIN)]
    );
    let mut lost = change.lost.clone();
    lost.sort();
    assert_eq!(lost, [closed, gone]);
    let after = before.after(&change, HistoryFloor::new(8));
    let since = |(channel, user)| after.since(channel, user).map(HistoryFloor::get);
    assert_eq!(since(kept), Some(5));
    assert_eq!(since(access(OPEN, ADMIN)), Some(8));
    assert_eq!([since(gone), since(closed)], [None, None]);
}

/// A ban takes every access away, an admin's too; nothing moves twice.
#[test]
fn a_ban_takes_the_accesses_away() {
    let all = change(&Accesses::default(), &[]);
    let before = Accesses::default().after(&all, HistoryFloor::new(3));
    assert!(change(&before, &[]).is_empty());
    let banned = change(&before, &[ADMIN]);
    let mut lost = banned.lost.clone();
    lost.sort();
    assert_eq!(lost, [access(OPEN, ADMIN), access(RESERVED, ADMIN)]);
    let after = before.after(&banned, HistoryFloor::new(7));
    assert!(change(&after, &[ADMIN]).is_empty());
    let back = change(&after, &[]);
    assert_eq!(back.gained, [access(OPEN, ADMIN), access(RESERVED, ADMIN)]);
}
