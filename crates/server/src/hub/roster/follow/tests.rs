use disvoice_protocol::{ChannelAudience, ChannelId, ChannelInfo, ServerMessage};
use tokio::sync::mpsc;

use super::super::Scope;
use super::super::tests::{drain, limit, session, user};
use super::*;
use crate::rights::Powers;
use crate::rights::fixtures::{Rank, roles_told, standings_told};
use crate::rights::table_of;
use crate::server_info::Layout;

const RESERVED: u64 = 2;

fn layout(audience: ChannelAudience) -> Layout {
    let channel = |id, audience| ChannelInfo {
        audience,
        ..crate::rights::channel_of(id)
    };
    Layout {
        categories: Vec::new(),
        channels: vec![
            channel(1, ChannelAudience::Everyone),
            channel(RESERVED, audience),
        ],
    }
}

fn event(channel: u64) -> (Scope, ServerMessage) {
    let channel_id = ChannelId::new(channel).unwrap();
    let message = ServerMessage::HistoryReset { channel_id };
    (Scope::Channel(channel_id), message)
}

fn enter(roster: &mut Roster, id: u64, rank: Rank) -> mpsc::Receiver<ServerMessage> {
    let (outbox, inbox) = mpsc::channel(8);
    roster.join(session(id, rank, 0), outbox, limit(5)).unwrap();
    inbox
}

/// A role widened and a channel narrowed by one change never cross: nobody
/// is told the new channels with their former roles, nor the reverse.
#[test]
fn a_role_and_a_channel_change_together() {
    let mut roster = Roster::default();
    let before = [(1, Rank::Member), (2, Rank::Admin)];
    roster.follow(table_of(1, &before, layout(ChannelAudience::Everyone)));
    let mut promoted = enter(&mut roster, 1, Rank::Member);
    let mut demoted = enter(&mut roster, 2, Rank::Admin);
    let after = [(1, Rank::Admin), (2, Rank::Member)];
    let reserved = layout(ChannelAudience::Admins);
    roster.follow(table_of(2, &after, reserved.clone()));
    let (scope, message) = event(RESERVED);
    roster.broadcast_to(scope, &message);

    let shown = |channels: &[ChannelInfo]| ServerMessage::LayoutChanged {
        categories: Vec::new(),
        channels: channels.to_vec(),
    };
    let roles = |user| [roles_told(&after, user), standings_told(&after)];
    let told = [
        &[shown(&reserved.channels)][..],
        &roles(1),
        std::slice::from_ref(&message),
    ];
    assert_eq!(drain(&mut promoted), told.concat());
    let told = [&[shown(&reserved.channels[..1])][..], &roles(2)];
    assert_eq!(drain(&mut demoted), told.concat());
}

/// Only what changed is told; an older table changes nothing.
#[test]
fn only_what_changed_is_told_and_an_older_table_is_ignored() {
    let mut roster = Roster::default();
    let member = [(1, Rank::Member)];
    roster.follow(table_of(1, &member, layout(ChannelAudience::Admins)));
    let mut inbox = enter(&mut roster, 1, Rank::Member);
    // A newcomer elsewhere: nothing of it concerns the channels.
    let newcomer = [(1, Rank::Member), (3, Rank::Member)];
    roster.follow(table_of(3, &newcomer, layout(ChannelAudience::Admins)));
    assert!(drain(&mut inbox).is_empty());
    let late = [(1, Rank::Admin)];
    roster.follow(table_of(2, &late, layout(ChannelAudience::Everyone)));
    assert!(drain(&mut inbox).is_empty());
    let standing = roster.standing_of(user(1).user_id);
    assert_eq!(standing.map(|(powers, _)| powers), Some(Powers::member()));
    let (scope, message) = event(RESERVED);
    roster.broadcast_to(scope, &message);
    assert!(drain(&mut inbox).is_empty());
}

/// An identity that the table no longer knows has no right left: its session
/// ends, and the others see it leave.
#[test]
fn an_unknown_identity_keeps_no_session() {
    let mut roster = Roster::default();
    let both = [(1, Rank::Member), (2, Rank::Admin)];
    roster.follow(table_of(1, &both, layout(ChannelAudience::Admins)));
    let mut other = enter(&mut roster, 1, Rank::Member);
    let mut gone = enter(&mut roster, 2, Rank::Admin);
    drain(&mut other);
    roster.follow(table_of(2, &both[..1], layout(ChannelAudience::Admins)));
    assert!(drain(&mut gone).is_empty());
    assert!(gone.is_closed());
    let user_id = user(2).user_id;
    let left = ServerMessage::UserDisconnected { user_id };
    assert_eq!(drain(&mut other), [left]);
}
