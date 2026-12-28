//! A direct message unread counts as a personal mention (F324): server
//! card, sorts, "Talking about you", app badge; among the figures, only
//! in the unread and the direct messages.

use disvoice_protocol::{
    ChannelId, DirectEvent, History, HistoryState, MentionSet, MentionedUsers, PinnedMessages,
    ServerMessage, UserId,
};

use super::super::home::{busy, figures, home};
use super::super::library::library;
use super::super::{DISCUSSION, Harness, ME, message_id};
use super::{BOB, BOB_PLACE, SERVER, listed, place, said, section, with, with_bob};
use crate::app::intent::Intent;
use crate::app::view::{HomeFigure, HomePage};
use crate::desktop::Badge;
use crate::state::conversations::fixtures::direct;

/// Connected, everything read in the channels, one unread message of
/// bob, on the home.
fn one_direct_unread() -> Harness {
    let mut harness = listed(vec![with_bob(3_000, true)]);
    let state = harness.states.servers.get_mut(&SERVER).unwrap();
    state.mark_read(ChannelId::new(DISCUSSION).unwrap(), message_id(1_000));
    harness.intent(Intent::OpenHome);
    harness
}

/// F324, F168, F171: the home is not calm with a single unread direct
/// message; it counts in the unread and the new "direct messages" figure,
/// in coral, not in the mentions of my name.
#[test]
fn one_unread_direct_message_keeps_the_home_busy() {
    let harness = one_direct_unread();
    assert!(matches!(home(&harness).page, HomePage::Busy(_)));
    let page = busy(&harness);
    assert_eq!(figures(&page), [1, 0, 1, 0, 1, 1]);
    let direct = page
        .figures
        .iter()
        .find(|figure| figure.figure == HomeFigure::DirectMessages)
        .unwrap();
    assert!(direct.alert);
}

/// F324, F153, F169: the server card counts it with the mentions, and
/// opens on the conversation, the most active place.
#[test]
fn the_card_counts_it_and_opens_the_conversation() {
    let mut harness = one_direct_unread();
    let page = busy(&harness);
    assert_eq!(page.cards[0].mentions.as_deref(), Some("1"));
    harness.intent(Intent::OpenHomeCard(SERVER));
    let view = harness.server_view();
    assert_eq!(view.chat().map(|chat| chat.id), Some(place(BOB_PLACE)));
}

/// F324, F170: "Talking about you" has an entry "{server} · {conversation}"
/// with the last message.
#[test]
fn talking_about_you_names_the_conversation() {
    let harness = one_direct_unread();
    let entry = &busy(&harness).mentions[0];
    assert_eq!(entry.place, "Chez nous · bob");
    assert_eq!(entry.channel, place(BOB_PLACE));
    assert_eq!(entry.count, "1");
    assert_eq!(
        entry
            .message
            .as_ref()
            .map(|message| message.author.as_str()),
        Some("bob")
    );
}

/// F324, F354: the app badge counts the unread direct message.
#[test]
fn the_app_badge_counts_an_unread_direct_message() {
    let harness = one_direct_unread();
    let shown = harness.model.desktop_shown(&harness.states);
    assert_eq!(shown.badge, Badge::Count(1));
}

/// F35, F324: once the conversation is shown in the foreground it is
/// read; in the background it stays unread.
#[test]
fn the_conversation_is_read_only_shown_in_the_foreground() {
    let mut harness = one_direct_unread();
    harness.model.desktop.foreground = false;
    harness.intent(Intent::OpenHomeCard(SERVER));
    harness.message(
        SERVER,
        ServerMessage::History(History {
            channel_id: place(BOB_PLACE),
            messages: vec![said(70, BOB_PLACE, (BOB, "bob"), 3_000)],
            older: HistoryState::Complete,
            newer: HistoryState::Complete,
            reactions: Vec::new(),
            pins: PinnedMessages::default(),
        }),
    );
    let state = harness.states.servers.get(&SERVER).unwrap();
    assert_eq!(state.unread(place(BOB_PLACE)), 1, "background");
    harness.intent(Intent::Desktop(
        crate::app::intent::DesktopIntent::Foreground(true),
    ));
    let state = harness.states.servers.get(&SERVER).unwrap();
    assert_eq!(state.unread(place(BOB_PLACE)), 0);
}

/// F324: a direct message that cites my `@nickname` does count among the
/// mentions of my name.
#[test]
fn a_real_mention_in_a_direct_message_counts_as_one() {
    let mut harness = one_direct_unread();
    let mut named = said(71, BOB_PLACE, (BOB, "bob"), 4_000);
    named.mentions = MentionSet::Users {
        users: MentionedUsers::new(vec![UserId::new(ME).unwrap()]).unwrap(),
    };
    harness.message(SERVER, ServerMessage::MessageCreated { message: named });
    assert_eq!(figures(&busy(&harness)), [2, 1, 2, 0, 1, 1]);
}

/// F322: bob's first message, deleted, takes its unread along: no badge
/// on the row, none on the app, and the conversation opened is empty.
#[test]
fn a_first_message_deleted_leaves_no_badge() {
    let mut harness = listed(Vec::new());
    let state = harness.states.servers.get_mut(&SERVER).unwrap();
    state.mark_read(ChannelId::new(DISCUSSION).unwrap(), message_id(1_000));
    let first = said(70, BOB_PLACE, (BOB, "bob"), 3_000);
    let conversation = direct(BOB_PLACE, with(BOB, "bob"), 3_000, (Some(first.clone()), 1));
    harness.message(
        SERVER,
        ServerMessage::Direct(DirectEvent::ConversationOpened { conversation }),
    );
    harness.message(SERVER, ServerMessage::MessageCreated { message: first });
    harness.message(
        SERVER,
        ServerMessage::MessageDeleted {
            channel_id: place(BOB_PLACE),
            message_id: message_id(70),
        },
    );
    assert_eq!(section(&harness).rows[0].unread, None);
    let shown = harness.model.desktop_shown(&harness.states);
    assert_eq!(shown.badge, Badge::Nothing);
    harness.intent(Intent::SelectChannel(place(BOB_PLACE)));
    let state = harness.states.servers.get(&SERVER).unwrap();
    assert_eq!(state.unread(place(BOB_PLACE)), 0);
}

/// F153, F169, F324: a single unread direct message puts its server ahead
/// of a server with more unread messages but no mention.
#[test]
fn a_single_direct_message_sorts_its_server_first() {
    let mut harness = one_direct_unread();
    let other = crate::servers::ServerId(2);
    harness.connect_in_background(2, "Ailleurs", disvoice_protocol::Role::Member);
    let cards = busy(&harness).cards;
    let order: Vec<_> = cards.iter().map(|card| card.server).collect();
    assert_eq!(order, [SERVER, other]);
    assert_eq!(cards[1].unread, "2 non lus");
}

/// F174, F177, F324: on "Your servers", the card counts the unread direct
/// message with the mentions, and the "Activity" sort puts its server ahead
/// of one with more unread messages but no mention.
#[test]
fn your_servers_counts_it_and_sorts_its_server_first() {
    let mut harness = one_direct_unread();
    harness.connect_in_background(2, "Ailleurs", disvoice_protocol::Role::Member);
    harness.intent(Intent::OpenServers);
    let view = library(&harness);
    let cards: Vec<(&str, &str)> = view
        .unfiled
        .iter()
        .map(|card| (card.name.as_str(), card.meta.as_str()))
        .collect();
    assert_eq!(
        cards,
        [("Chez nous", "1 non lu · @ 1"), ("Ailleurs", "2 non lus")]
    );
}
