//! A member's card opened from the home, on the server of the entry
//! (F308); a card asked for a server that is not on screen opens
//! nothing. Number of members under the server name and on its home
//! card (F169, F314).

use crate::state::Role;
use disvoice_protocol::{
    MemberCount, MentionSet, MentionedUsers, MessageBody, ProfileEvent, ServerMessage,
};

use super::home::{busy, home, set_unread, unread};
use super::member_card_places::click;
use super::{BOB, DISCUSSION, Harness, ME, SALON, channel, message, user, welcome};
use crate::app::intent::{CardTarget, Intent, MemberCardIntent};
use crate::app::view::HomePage;
use crate::i18n::{Lang, WelcomeText};
use crate::servers::{ConnectionStatus, RetryCause, ServerEventKind, ServerId, StopReason};
use crate::state::ServerState;

const TWO: ServerId = ServerId(2);

fn two_servers_at_home() -> Harness {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Member);
    harness.connect(2, "Deux", Role::Member);
    harness.intent(Intent::OpenHome);
    harness
}

fn count(members: u64) -> ServerMessage {
    ServerMessage::Profile(ProfileEvent::MemberCountChanged {
        count: MemberCount::new(members).unwrap(),
    })
}

/// F171, F308: an avatar of a "Live" card opens the card of its
/// participant, on the server of the card.
#[test]
fn a_live_face_on_the_home_opens_the_card_on_its_server() {
    let mut harness = two_servers_at_home();
    let HomePage::Calm(calm) = home(&harness).page else {
        panic!("calm home expected");
    };
    let room = calm.live.iter().find(|room| room.server == TWO);
    let room = room.expect("live room of Deux");
    assert_eq!(room.channel, channel(SALON));
    let target = room.faces[0].card;
    assert_eq!(click(&mut harness, target), Some((TWO, user(BOB))));
}

/// F170, F308: the author of an entry of "Talking about you" opens
/// their card, on the server of the entry.
#[test]
fn the_author_of_a_mention_entry_opens_the_card_on_its_server() {
    let mut harness = two_servers_at_home();
    let mut mention = message(50, DISCUSSION, BOB);
    mention.content =
        disvoice_protocol::MessageContent::text(MessageBody::new("@alice tu viens ?").unwrap());
    mention.mentions = MentionSet::Users {
        users: MentionedUsers::new(vec![user(ME)]).unwrap(),
    };
    harness.message(TWO, ServerMessage::MessageCreated { message: mention });
    let entry = busy(&harness).mentions.remove(0);
    assert_eq!(entry.server, TWO);
    let target = entry.message.expect("known message").author_card;
    assert_eq!(click(&mut harness, target), Some((TWO, user(BOB))));
}

/// F308: a card is only opened for a server on screen, alone or through
/// the home, and with its link up: not from "Your servers", nor for
/// another server than the displayed one, nor for a server reconnecting
/// or stopped, whose state the manager keeps.
#[test]
fn a_card_needs_its_server_on_screen_and_online() {
    let mut harness = two_servers_at_home();
    harness.intent(Intent::SelectServer(ServerId(1)));
    let other = CardTarget::new(TWO, user(BOB));
    assert_eq!(click(&mut harness, other), None);
    assert!(harness.view().modal.is_none());
    harness.intent(Intent::OpenServers);
    assert_eq!(click(&mut harness, other), None);
    harness.intent(Intent::OpenHome);
    let reconnecting = ConnectionStatus::Reconnecting {
        attempt: 1,
        retry_in: std::time::Duration::from_secs(1),
        cause: RetryCause::ServerFull,
    };
    harness.event(TWO, ServerEventKind::Status(reconnecting));
    assert!(harness.states.servers.contains_key(&TWO), "state kept");
    assert_eq!(click(&mut harness, other), None);
    let here = CardTarget::new(ServerId(1), user(BOB));
    assert_eq!(click(&mut harness, here), Some((ServerId(1), user(BOB))));
    harness.intent(Intent::MemberCard(MemberCardIntent::Close));
    let stopped = ConnectionStatus::Stopped(StopReason::Kicked);
    harness.event(ServerId(1), ServerEventKind::Status(stopped));
    assert_eq!(click(&mut harness, here), None);
}

/// F314: « {n} en ligne · {m} membres » under the server name, from
/// `welcome`, then followed by `member_count_changed` without
/// reloading; the same on the home card (F169).
#[test]
fn the_member_count_comes_with_welcome_and_follows() {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Member);
    assert_eq!(harness.server_view().online, "2 en ligne · 12 membres");
    // A mention: the home is the ordinary one, with its cards.
    set_unread(&mut harness, 1, "Un", vec![unread(DISCUSSION, 2, 1, 0)]);
    harness.message(ServerId(1), count(13));
    assert_eq!(harness.server_view().online, "2 en ligne · 13 membres");
    harness.intent(Intent::OpenHome);
    let HomePage::Busy(page) = home(&harness).page else {
        panic!("ordinary home expected");
    };
    assert_eq!(page.cards[0].online, "2 en ligne · 13 membres");
}

/// F314: alone on a new server, « 1 en ligne · 1 membre ».
#[test]
fn one_online_and_one_member_are_singular() {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Member);
    let mut alone = welcome("Un", Role::Member);
    alone
        .server
        .users
        .retain(|online| online.user_id == user(ME));
    alone.server.voice_states.clear();
    alone.server.member_count = Some(MemberCount::new(1).unwrap());
    let state = ServerState::from_welcome(&alone);
    harness.states.servers.insert(ServerId(1), state);
    assert_eq!(harness.server_view().online, "1 en ligne · 1 membre");
    // F602: a server that does not tell a visitor how many they are.
    alone.server.member_count = None;
    let state = ServerState::from_welcome(&alone);
    harness.states.servers.insert(ServerId(1), state);
    assert_eq!(harness.server_view().online, "1 en ligne");
    let english = |online, members| WelcomeText::Online { online, members }.text(Lang::En);
    assert_eq!(english(1, Some(1)), "1 online · 1 member");
    assert_eq!(english(1, None), "1 online");
    assert_eq!(english(12, Some(41)), "12 online · 41 members");
}
