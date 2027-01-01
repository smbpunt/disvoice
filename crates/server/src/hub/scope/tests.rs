//! Who receives a broadcast, by their rights and by whom they know.

use std::sync::Arc;

use super::*;
use crate::channel_settings::OwnSettings;
use crate::channel_settings::fixtures::{channel, open_layout, reserved, with_history};
use crate::rights::Powers;
use crate::rights::fixtures::Rank;
use crate::rights::table_since;
use crate::server_info::Layout;
use disvoice_protocol::{ChannelType, HistoryMode};

fn viewer(powers: Powers) -> Viewer {
    Viewer::new(powers)
}

/// The policies after each of these layouts, one replacing the other; a
/// member and an admin whose floor is 5 in the channels they see.
fn policies(layouts: &[Layout]) -> Policies {
    let ranks = [(99, Rank::Member), (98, Rank::Admin)];
    let mut policies = Policies::default();
    let mut before = Arc::new(RightsTable::default());
    for (number, layout) in (1..).zip(layouts) {
        let after = table_since(number, &ranks, layout.clone(), &[(99, 5), (98, 5)]);
        policies.update(&before, &after);
        before = after;
    }
    policies
}

fn other() -> UserId {
    UserId::new(99).unwrap()
}

/// An admin.
fn chief() -> UserId {
    UserId::new(98).unwrap()
}

/// Channel 1 open to everyone, and channel 2 with these settings, whose
/// history is read whole.
fn layout(own: OwnSettings) -> Layout {
    let full = with_history(own, HistoryMode::Full);
    open_layout(vec![
        channel(1, ChannelType::Text, OwnSettings::default()),
        channel(2, ChannelType::Text, full),
    ])
}

#[test]
fn scopes_follow_the_rights_of_each_viewer() {
    let policies = policies(&[layout(reserved())]);
    let (member, admin) = (viewer(Powers::member()), viewer(Powers::admin()));
    let public = ChannelId::new(1).unwrap();
    let reserved = ChannelId::new(2).unwrap();
    let message = |channel, id| Scope::Message {
        channel,
        id: MessageId::new(id).unwrap(),
    };
    assert!(policies.admits(other(), member, Scope::Everyone));
    assert!(policies.admits(other(), member, Scope::Channel(public)));
    assert!(!policies.admits(other(), member, Scope::Channel(reserved)));
    assert!(policies.admits(chief(), admin, Scope::Channel(reserved)));
    // Floor: since arrival in channel 1, full in channel 2.
    assert!(!policies.admits(other(), member, message(public, 5)));
    assert!(policies.admits(other(), member, message(public, 6)));
    assert!(!policies.admits(other(), member, message(reserved, 1)));
    assert!(policies.admits(chief(), admin, message(reserved, 1)));
    // Guest of the reserved channel: its voice, not its chat (F110).
    let guest = Viewer {
        guest: Some(reserved),
        ..member
    };
    assert!(policies.admits(other(), guest, Scope::Channel(reserved)));
    assert!(!policies.admits(other(), guest, message(reserved, 9)));
    // Chat of a channel, whatever the floor; storage: admins only.
    assert!(policies.admits(other(), member, Scope::Chat(public)));
    assert!(!policies.admits(other(), member, Scope::Chat(reserved)));
    assert!(!policies.admits(other(), guest, Scope::Chat(reserved)));
    assert!(policies.admits(chief(), admin, Scope::Chat(reserved)));
    assert!(!policies.admits(other(), member, Scope::Storage));
    assert!(policies.admits(chief(), admin, Scope::Storage));
    assert!(!policies.admits(other(), member, Scope::PreviewSettings));
    assert!(policies.admits(chief(), admin, Scope::PreviewSettings));
    assert!(!policies.admits(other(), member, Scope::PlaybackStatus));
    assert!(policies.admits(chief(), admin, Scope::PlaybackStatus));
    assert!(!policies.admits(other(), member, Scope::Members(MembersNews::Any)));
    assert!(policies.admits(chief(), admin, Scope::Members(MembersNews::Any)));
}

#[test]
fn unknown_channels_reach_nobody_and_deleted_ones_keep_their_policy() {
    let member = viewer(Powers::member());
    let unknown = ChannelId::new(9).unwrap();
    let hidden = ChannelId::new(2).unwrap();
    let (closed, opened) = (layout(reserved()), layout(OwnSettings::default()));
    let none = open_layout(Vec::new());
    let gone = policies(&[closed.clone(), none.clone()]);
    assert!(!gone.admits(other(), member, Scope::Channel(unknown)));
    assert!(!gone.admits(other(), member, Scope::Channel(hidden)));
    let gone = policies(&[closed, opened, none]);
    assert!(gone.admits(other(), member, Scope::Channel(hidden)));
}

/// Whoever loses access to the channel learns their own departure, and only
/// once if they still see it (layout not yet received, race).
#[test]
fn departures_reach_the_leaving_user_exactly_once() {
    let policies = policies(&[layout(reserved())]);
    let reserved = ChannelId::new(2).unwrap();
    let (leaving, member) = (UserId::new(7).unwrap(), viewer(Powers::member()));
    let departure = Scope::Departure {
        channel: reserved,
        user: leaving,
    };
    assert!(policies.admits(leaving, member, departure));
    assert!(!policies.admits(other(), member, departure));
    assert!(policies.admits(other(), viewer(Powers::admin()), departure));
    assert!(policies.admits(leaving, viewer(Powers::admin()), departure));
}

/// F440: only the present user receives it, and no longer once the
/// channel is hidden from them.
#[test]
fn present_scope_reaches_that_user_only_while_they_see_the_channel() {
    let policies = policies(&[layout(reserved())]);
    let (present, member) = (UserId::new(7).unwrap(), viewer(Powers::member()));
    let scope = |channel| Scope::Present {
        channel: ChannelId::new(channel).unwrap(),
        user: present,
    };
    assert!(policies.admits(present, member, scope(1)));
    assert!(!policies.admits(other(), member, scope(1)));
    assert!(!policies.admits(other(), viewer(Powers::admin()), scope(1)));
    assert!(!policies.admits(present, member, scope(2)));
    let guest = Viewer {
        guest: ChannelId::new(2).ok(),
        ..member
    };
    assert!(policies.admits(present, guest, scope(2)));
}

/// F460: the sharer and the admins, or the only one of them it is for.
#[test]
fn watchers_reach_the_sharer_and_the_admins_only() {
    let policies = policies(&[layout(reserved())]);
    let [sharer, admin] = [7, 8].map(|id| UserId::new(id).unwrap());
    let scope = |channel, reader| Scope::Watchers {
        channel: ChannelId::new(channel).unwrap(),
        sharer,
        reader,
    };
    let reached = |scope| {
        [
            (sharer, Powers::member()),
            (admin, Powers::admin()),
            (other(), Powers::member()),
        ]
        .map(|(user, powers)| policies.admits(user, viewer(powers), scope))
    };
    assert_eq!(reached(scope(1, None)), [true, true, false]);
    assert_eq!(reached(scope(2, None)), [false, true, false]);
    assert_eq!(reached(scope(9, None)), [false, false, false], "unknown");
    assert_eq!(reached(scope(1, Some(admin))), [false, true, false]);
    assert_eq!(reached(scope(1, Some(other()))), [false, false, false]);
}
